#pragma once

#include "../interfaces/IDatagramTransport.hpp"

#include <asio.hpp>

#include <atomic>
#include <array>
#include <deque>
#include <memory>
#include <mutex>
#include <optional>

namespace hmp::transport {

struct UdpTransportConfig {
    Endpoint remote;
    std::size_t maxDatagramSize{1200};
    std::size_t maxQueuedFrames{256};
    std::size_t maxQueuedBytes{1024 * 1024};
};

// Connected UDP adapter: all sends go to the configured peer and received
// datagrams are delivered as opaque frames. Handlers run on the supplied
// io_context; they are never called inline by the public methods.
class UdpTransport final : public IDatagramTransport,
                           public std::enable_shared_from_this<UdpTransport> {
public:
    UdpTransport(asio::io_context& io, UdpTransportConfig config);
    ~UdpTransport() override;

    [[nodiscard]] TransportType type() const noexcept override { return TransportType::Udp; }
    [[nodiscard]] TransportState state() const noexcept override;
    [[nodiscard]] TransportCapabilities capabilities() const noexcept override;

    void asyncStart(StartHandler handler) override;
    void asyncSend(SharedBuffer frame, SendHandler handler) override;
    void asyncReceive(ReceiveHandler handler) override;
    void close() noexcept override;

private:
    struct PendingSend {
        SharedBuffer frame;
        SendHandler handler;
    };

    void startOnStrand();
    void completeStart(std::expected<void, TransportError> result);
    bool transition(TransportState from, TransportState to) noexcept;
    void beginReceive();
    void beginSend();
    void finish(TransportError error) noexcept;
    static bool isTransientReceiveError(const asio::error_code& error) noexcept;
    static TransportError mapError(const asio::error_code& error) noexcept;

    asio::strand<asio::io_context::executor_type> strand_;
    asio::ip::udp::socket socket_;
    asio::ip::udp::resolver resolver_;
    UdpTransportConfig config_;
    std::atomic<TransportState> state_{TransportState::Idle};
    std::array<std::byte, 65535> receiveBuffer_{};
    std::deque<PendingSend> sendQueue_;
    std::deque<ReceivedFrame> receiveQueue_;
    std::size_t queuedBytes_{};
    std::size_t receivedBytes_{};
    bool sendInProgress_{};
    StartHandler startHandler_;
    std::optional<ReceiveHandler> receiveHandler_;
};

} // namespace hmp::transport
