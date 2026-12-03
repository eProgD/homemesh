#include "UdpTransport.hpp"

#include <gtest/gtest.h>

#include <chrono>
#include <cstddef>
#include <expected>
#include <memory>
#include <optional>

namespace hmp::transport {
namespace {

using namespace std::chrono_literals;
using asio::ip::udp;
using Result = std::expected<void, TransportError>;
using ReceiveResult = std::expected<ReceivedFrame, TransportError>;

SharedBuffer makeFrame(std::size_t size) {
    return std::make_shared<const Buffer>(size, std::byte{0x5A});
}

class UdpTransportTest : public ::testing::Test {
protected:
    void TearDown() override {
        if (transport_) {
            transport_->close();
            EXPECT_TRUE(runUntil([&] { return transport_->state() == TransportState::Closed; }));
        }
    }

    template <class Predicate>
    bool runUntil(Predicate done, std::chrono::milliseconds timeout = 5s) {
        const auto deadline = std::chrono::steady_clock::now() + timeout;
        while (!done() && std::chrono::steady_clock::now() < deadline) {
            io_.restart();
            io_.run_one_for(10ms);
        }
        return done();
    }

    void create(UdpTransportConfig config = {}) {
        config.remote = {"127.0.0.1", peer_.local_endpoint().port()};
        transport_ = std::make_shared<UdpTransport>(io_, config);
    }

    bool connect() {
        std::optional<Result> started;
        transport_->asyncStart([&](Result result) { started = result; });
        return runUntil([&] { return started.has_value(); }) && started->has_value();
    }

    Result send(SharedBuffer frame) {
        std::optional<Result> sent;
        transport_->asyncSend(std::move(frame), [&](Result result) { sent = result; });
        if (!runUntil([&] { return sent.has_value(); })) return std::unexpected(TransportError::ConnectionTimeout);
        return *sent;
    }

    // Waits for one datagram at the peer, then answers with replySize bytes.
    bool peerReplies(std::size_t replySize) {
        Buffer buffer(2000);
        udp::endpoint sender;
        bool received = false;
        peer_.async_receive_from(asio::buffer(buffer), sender,
                                 [&](const asio::error_code& ec, std::size_t) { received = !ec; });
        if (!runUntil([&] { return received; })) {
            peer_.cancel();
            runUntil([] { return false; }, 50ms);
            return false;
        }
        return peer_.send_to(asio::buffer(*makeFrame(replySize)), sender) == replySize;
    }

    asio::io_context io_;
    udp::socket peer_{io_, udp::endpoint{asio::ip::address_v4::loopback(), 0}};
    std::shared_ptr<UdpTransport> transport_;
};

TEST_F(UdpTransportTest, ExchangesFramesOnceStarted) {
    create();
    std::optional<ReceiveResult> received;
    // Receiving from inside the start handler must work: the transport is ready by then.
    transport_->asyncStart([&](Result result) {
        ASSERT_TRUE(result.has_value());
        transport_->asyncReceive([&](ReceiveResult frame) { received = std::move(frame); });
        transport_->asyncSend(makeFrame(100), nullptr);
    });
    ASSERT_TRUE(peerReplies(42));
    ASSERT_TRUE(runUntil([&] { return received.has_value(); }));
    ASSERT_TRUE(received->has_value());
    EXPECT_EQ((*received)->data->size(), 42u);
}

TEST_F(UdpTransportTest, SecondStartFails) {
    create();
    ASSERT_TRUE(connect());
    EXPECT_FALSE(connect());
    EXPECT_EQ(transport_->state(), TransportState::Connected);
}

TEST_F(UdpTransportTest, InvalidConfigFailsStart) {
    create({.remote = {}, .maxDatagramSize = 0});
    std::optional<Result> started;
    transport_->asyncStart([&](Result result) { started = result; });
    ASSERT_TRUE(runUntil([&] { return started.has_value(); }));
    ASSERT_FALSE(started->has_value());
    EXPECT_EQ(started->error(), TransportError::ProtocolError);
    EXPECT_EQ(transport_->state(), TransportState::Failed);
}

TEST_F(UdpTransportTest, CloseDuringStartCancelsItOnce) {
    create();
    int calls = 0;
    Result last;
    transport_->asyncStart([&](Result result) {
        ++calls;
        last = result;
    });
    transport_->close();
    runUntil([] { return false; }, 100ms);
    EXPECT_EQ(calls, 1);
    ASSERT_FALSE(last.has_value());
    EXPECT_EQ(last.error(), TransportError::Cancelled);
}

TEST_F(UdpTransportTest, SurvivesPeerRestart) {
    create();
    const auto endpoint = peer_.local_endpoint();
    ASSERT_TRUE(connect());
    std::optional<ReceiveResult> received;
    transport_->asyncReceive([&](ReceiveResult frame) { received = std::move(frame); });

    peer_.close();
    // Individual sends may report the ICMP error; the transport itself must stay up.
    for (int i = 0; i < 3; ++i) {
        (void)send(makeFrame(100));
        runUntil([] { return false; }, 50ms);
    }
    ASSERT_EQ(transport_->state(), TransportState::Connected);
    ASSERT_FALSE(received.has_value());

    peer_ = udp::socket{io_, endpoint};
    ASSERT_TRUE(send(makeFrame(100)).has_value());
    ASSERT_TRUE(peerReplies(42));
    ASSERT_TRUE(runUntil([&] { return received.has_value(); }));
    EXPECT_TRUE(received->has_value());
}

TEST_F(UdpTransportTest, RejectsInvalidFrameSizes) {
    create({.remote = {}, .maxDatagramSize = 100});
    ASSERT_TRUE(connect());
    EXPECT_TRUE(send(makeFrame(100)).has_value());
    EXPECT_EQ(send(makeFrame(101)), Result{std::unexpected(TransportError::MessageTooLarge)});
    EXPECT_EQ(send(makeFrame(0)), Result{std::unexpected(TransportError::ProtocolError)});
    EXPECT_EQ(send(nullptr), Result{std::unexpected(TransportError::ProtocolError)});
}

TEST_F(UdpTransportTest, ReportsOversizedIncomingDatagram) {
    create({.remote = {}, .maxDatagramSize = 100});
    ASSERT_TRUE(connect());
    std::optional<ReceiveResult> received;
    transport_->asyncReceive([&](ReceiveResult frame) { received = std::move(frame); });
    ASSERT_TRUE(send(makeFrame(10)).has_value());
    ASSERT_TRUE(peerReplies(101));
    ASSERT_TRUE(runUntil([&] { return received.has_value(); }));
    ASSERT_FALSE(received->has_value());
    EXPECT_EQ(received->error(), TransportError::MessageTooLarge);
}

TEST_F(UdpTransportTest, FullSendQueueRejectsFrame) {
    create({.remote = {}, .maxQueuedFrames = 1});
    ASSERT_TRUE(connect());
    std::optional<Result> first;
    std::optional<Result> second;
    transport_->asyncSend(makeFrame(10), [&](Result result) { first = result; });
    transport_->asyncSend(makeFrame(10), [&](Result result) { second = result; });
    ASSERT_TRUE(runUntil([&] { return first.has_value() && second.has_value(); }));
    EXPECT_TRUE(first->has_value());
    ASSERT_FALSE(second->has_value());
    EXPECT_EQ(second->error(), TransportError::QueueFull);
}

TEST_F(UdpTransportTest, CloseCancelsPendingReceive) {
    create();
    ASSERT_TRUE(connect());
    std::optional<ReceiveResult> received;
    transport_->asyncReceive([&](ReceiveResult frame) { received = std::move(frame); });
    runUntil([] { return false; }, 20ms);
    transport_->close();
    ASSERT_TRUE(runUntil([&] { return received.has_value(); }));
    ASSERT_FALSE(received->has_value());
    EXPECT_EQ(received->error(), TransportError::Cancelled);
}

} // namespace
} // namespace hmp::transport
