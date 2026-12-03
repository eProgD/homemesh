#pragma once

#include "ITransport.hpp"
#include "TransportError.hpp"

#include <expected>
#include <functional>

namespace hmp::transport {

class IDatagramTransport : public ITransport {
public:
    using StartHandler = std::function<void(std::expected<void, TransportError>)>;
    using ReceiveHandler = std::function<void(std::expected<ReceivedFrame, TransportError>)>;
    using SendHandler = std::function<void(std::expected<void, TransportError>)>;

    // Completes exactly once: on success the transport is ready to send and receive.
    virtual void asyncStart(StartHandler handler) = 0;
    virtual void asyncSend(SharedBuffer frame, SendHandler handler) = 0;
    virtual void asyncReceive(ReceiveHandler handler) = 0;
};

} // namespace hmp::transport
