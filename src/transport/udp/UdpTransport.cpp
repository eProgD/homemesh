#include "UdpTransport.hpp"

#include <algorithm>
#include <utility>

namespace hmp::transport {
namespace {

void postResult(asio::any_io_executor executor, IDatagramTransport::SendHandler handler,
                std::expected<void, TransportError> result) {
    if (handler) {
        asio::post(executor, [handler = std::move(handler), result]() mutable {
            handler(result);
        });
    }
}

} // namespace

UdpTransport::UdpTransport(asio::io_context& io, UdpTransportConfig config)
    : strand_(asio::make_strand(io)), socket_(io), resolver_(io), config_(std::move(config)) {}

UdpTransport::~UdpTransport() = default;

TransportState UdpTransport::state() const noexcept {
    return state_.load(std::memory_order_acquire);
}

TransportCapabilities UdpTransport::capabilities() const noexcept {
    return {.datagram = true,
            .reliableDelivery = false,
            .orderedDelivery = false,
            .supportsMigration = false,
            .maxPayloadSize = config_.maxDatagramSize};
}

void UdpTransport::asyncStart(StartHandler handler) {
    if (!transition(TransportState::Idle, TransportState::Starting)) {
        postResult(strand_, std::move(handler), std::unexpected(TransportError::ProtocolError));
        return;
    }
    asio::post(strand_, [self = shared_from_this(), handler = std::move(handler)]() mutable {
        self->startHandler_ = std::move(handler);
        self->startOnStrand();
    });
}

bool UdpTransport::transition(TransportState from, TransportState to) noexcept {
    return state_.compare_exchange_strong(from, to, std::memory_order_acq_rel);
}

void UdpTransport::completeStart(std::expected<void, TransportError> result) {
    if (auto handler = std::exchange(startHandler_, nullptr)) handler(result);
}

void UdpTransport::startOnStrand() {
    if (state() != TransportState::Starting) {
        // close() won the race, and its cleanup may already have run.
        completeStart(std::unexpected(TransportError::Cancelled));
        return;
    }
    if (config_.remote.host.empty() || config_.remote.port == 0 ||
        config_.maxDatagramSize == 0 || config_.maxDatagramSize > receiveBuffer_.size() ||
        config_.maxQueuedFrames == 0 || config_.maxQueuedBytes < config_.maxDatagramSize) {
        finish(TransportError::ProtocolError);
        return;
    }

    // A failed transition means close() was called; its cleanup completes the handler.
    if (!transition(TransportState::Starting, TransportState::Connecting)) return;
    resolver_.async_resolve(config_.remote.host, std::to_string(config_.remote.port),
        asio::bind_executor(strand_, [self = shared_from_this()](const asio::error_code& ec,
                                                                 asio::ip::udp::resolver::results_type results) {
            if (self->state() != TransportState::Connecting) return;
            if (ec || results.empty()) {
                self->finish(ec == asio::error::host_not_found ? TransportError::NetworkUnreachable
                                                               : mapError(ec));
                return;
            }
            const auto endpoint = results.begin()->endpoint();
            asio::error_code openError;
            self->socket_.open(endpoint.protocol(), openError);
            if (openError) {
                self->finish(mapError(openError));
                return;
            }
            self->socket_.async_connect(endpoint, asio::bind_executor(self->strand_,
                [self](const asio::error_code& connectError) {
                    if (self->state() != TransportState::Connecting) return;
                    if (connectError) {
                        self->finish(mapError(connectError));
                        return;
                    }
                    if (!self->transition(TransportState::Connecting, TransportState::Connected)) return;
                    self->beginReceive();
                    self->completeStart({});
                }));
        }));
}

void UdpTransport::asyncSend(SharedBuffer frame, SendHandler handler) {
    asio::post(strand_, [self = shared_from_this(), frame = std::move(frame),
                         handler = std::move(handler)]() mutable {
        if (self->state() != TransportState::Connected) {
            postResult(self->strand_, std::move(handler), std::unexpected(TransportError::Cancelled));
            return;
        }
        if (!frame || frame->empty()) {
            postResult(self->strand_, std::move(handler), std::unexpected(TransportError::ProtocolError));
            return;
        }
        if (frame->size() > self->config_.maxDatagramSize) {
            postResult(self->strand_, std::move(handler), std::unexpected(TransportError::MessageTooLarge));
            return;
        }
        if (self->sendQueue_.size() >= self->config_.maxQueuedFrames ||
            frame->size() > self->config_.maxQueuedBytes - self->queuedBytes_) {
            postResult(self->strand_, std::move(handler), std::unexpected(TransportError::QueueFull));
            return;
        }
        self->queuedBytes_ += frame->size();
        self->sendQueue_.push_back({std::move(frame), std::move(handler)});
        self->beginSend();
    });
}

void UdpTransport::beginSend() {
    if (sendInProgress_ || sendQueue_.empty() || state() != TransportState::Connected) return;
    sendInProgress_ = true;
    const auto frame = sendQueue_.front().frame;
    socket_.async_send(asio::buffer(*frame), asio::bind_executor(strand_,
        [self = shared_from_this(), frame](const asio::error_code& ec, std::size_t sent) {
            if (self->sendQueue_.empty()) return;
            auto item = std::move(self->sendQueue_.front());
            self->sendQueue_.pop_front();
            self->queuedBytes_ -= item.frame->size();
            self->sendInProgress_ = false;
            if (item.handler) {
                if (!ec && sent == frame->size()) item.handler(std::expected<void, TransportError>{});
                else item.handler(std::unexpected(ec ? mapError(ec) : TransportError::IoError));
            }
            self->beginSend();
        }));
}

void UdpTransport::asyncReceive(ReceiveHandler handler) {
    asio::post(strand_, [self = shared_from_this(), handler = std::move(handler)]() mutable {
        if (self->receiveHandler_) {
            if (handler) handler(std::unexpected(TransportError::QueueFull));
            return;
        }
        if (self->state() != TransportState::Connected) {
            if (handler) handler(std::unexpected(TransportError::Cancelled));
            return;
        }
        if (!self->receiveQueue_.empty()) {
            auto frame = std::move(self->receiveQueue_.front());
            self->receiveQueue_.pop_front();
            self->receivedBytes_ -= frame.data->size();
            if (handler) handler(std::move(frame));
            return;
        }
        self->receiveHandler_ = std::move(handler);
    });
}

void UdpTransport::beginReceive() {
    socket_.async_receive(asio::buffer(receiveBuffer_), asio::bind_executor(strand_,
        [self = shared_from_this()](const asio::error_code& ec, std::size_t received) {
            if (self->state() != TransportState::Connected) return;
            if (isTransientReceiveError(ec)) {
                self->beginReceive();
                return;
            }
            if (ec) {
                self->finish(mapError(ec));
                return;
            }
            if (received > self->config_.maxDatagramSize) {
                if (self->receiveHandler_) {
                    auto handler = std::move(*self->receiveHandler_);
                    self->receiveHandler_.reset();
                    handler(std::unexpected(TransportError::MessageTooLarge));
                }
            } else {
                auto bytes = std::make_shared<Buffer>(received);
                std::copy_n(self->receiveBuffer_.begin(), received, bytes->begin());
                ReceivedFrame frame{std::move(bytes), TransportType::Udp,
                                    std::chrono::steady_clock::now()};
                if (self->receiveHandler_) {
                    auto handler = std::move(*self->receiveHandler_);
                    self->receiveHandler_.reset();
                    handler(std::move(frame));
                } else if (self->receiveQueue_.size() < self->config_.maxQueuedFrames &&
                           received <= self->config_.maxQueuedBytes - self->receivedBytes_) {
                    self->receivedBytes_ += received;
                    self->receiveQueue_.push_back(std::move(frame));
                }
            }
            self->beginReceive();
        }));
}

void UdpTransport::close() noexcept {
    auto current = state_.load(std::memory_order_acquire);
    while (current != TransportState::Closed && current != TransportState::Closing &&
           !state_.compare_exchange_weak(current, TransportState::Closing,
                                         std::memory_order_acq_rel)) {}
    if (current == TransportState::Closed || current == TransportState::Closing) return;
    asio::post(strand_, [self = shared_from_this()] {
        self->resolver_.cancel();
        asio::error_code ignored;
        self->socket_.cancel(ignored);
        self->socket_.close(ignored);
        self->completeStart(std::unexpected(TransportError::Cancelled));
        if (self->receiveHandler_) {
            auto handler = std::move(*self->receiveHandler_);
            self->receiveHandler_.reset();
            handler(std::unexpected(TransportError::Cancelled));
        }
        while (!self->sendQueue_.empty()) {
            auto item = std::move(self->sendQueue_.front());
            self->sendQueue_.pop_front();
            if (item.handler) item.handler(std::unexpected(TransportError::Cancelled));
        }
        self->queuedBytes_ = 0;
        self->receiveQueue_.clear();
        self->receivedBytes_ = 0;
        self->sendInProgress_ = false;
        self->state_.store(TransportState::Closed, std::memory_order_release);
    });
}

void UdpTransport::finish(TransportError error) noexcept {
    state_.store(TransportState::Failed, std::memory_order_release);
    asio::error_code ignored;
    resolver_.cancel();
    socket_.cancel(ignored);
    socket_.close(ignored);
    completeStart(std::unexpected(error));
    if (receiveHandler_) {
        auto handler = std::move(*receiveHandler_);
        receiveHandler_.reset();
        handler(std::unexpected(error));
    }
    while (!sendQueue_.empty()) {
        auto item = std::move(sendQueue_.front());
        sendQueue_.pop_front();
        if (item.handler) item.handler(std::unexpected(error));
    }
    queuedBytes_ = 0;
    receiveQueue_.clear();
    receivedBytes_ = 0;
    sendInProgress_ = false;
}

// On a connected UDP socket these report ICMP errors caused by earlier sends. ICMP is
// unauthenticated and the peer may come back, so they must not tear the transport down.
bool UdpTransport::isTransientReceiveError(const asio::error_code& error) noexcept {
    return error == asio::error::connection_refused || error == asio::error::connection_reset ||
           error == asio::error::network_unreachable || error == asio::error::host_unreachable;
}

TransportError UdpTransport::mapError(const asio::error_code& error) noexcept {
    if (error == asio::error::operation_aborted) return TransportError::Cancelled;
    if (error == asio::error::connection_refused) return TransportError::ConnectionRefused;
    if (error == asio::error::network_unreachable || error == asio::error::host_unreachable)
        return TransportError::NetworkUnreachable;
    if (error == asio::error::timed_out) return TransportError::ConnectionTimeout;
    if (error == asio::error::connection_reset) return TransportError::ConnectionReset;
    return TransportError::IoError;
}

} // namespace hmp::transport
