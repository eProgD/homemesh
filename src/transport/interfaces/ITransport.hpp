#pragma once

#include "TransportTypes.hpp"

namespace hmp::transport {

class ITransport {
public:
    virtual ~ITransport() = default;
    [[nodiscard]] virtual TransportType type() const noexcept = 0;
    [[nodiscard]] virtual TransportState state() const noexcept = 0;
    [[nodiscard]] virtual TransportCapabilities capabilities() const noexcept = 0;
    virtual void close() noexcept = 0;
};

} // namespace hmp::transport
