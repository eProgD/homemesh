#pragma once

namespace hmp::transport {

enum class TransportError {
    NetworkUnreachable,
    ConnectionRefused,
    ConnectionTimeout,
    ConnectionReset,
    MessageTooLarge,
    QueueFull,
    IoError,
    Cancelled,
    ProtocolError,
};

} // namespace hmp::transport
