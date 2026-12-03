#pragma once

#include <chrono>
#include <cstddef>
#include <cstdint>
#include <memory>
#include <string>
#include <vector>

namespace hmp::transport {

enum class TransportType { Udp, TcpTls, Quic, Relay };

enum class TransportState {
    Idle,
    Starting,
    Connecting,
    Connected,
    Degraded,
    Closing,
    Closed,
    Failed,
};

using Buffer = std::vector<std::byte>;
using SharedBuffer = std::shared_ptr<const Buffer>;

struct Endpoint {
    std::string host;
    std::uint16_t port{};
};

struct ReceivedFrame {
    SharedBuffer data;
    TransportType transport{TransportType::Udp};
    std::chrono::steady_clock::time_point receivedAt;
};

struct TransportCapabilities {
    bool datagram{};
    bool reliableDelivery{};
    bool orderedDelivery{};
    bool supportsMigration{};
    std::size_t maxPayloadSize{};
};

} // namespace hmp::transport
