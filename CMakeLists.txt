cmake_minimum_required(VERSION 3.25)

project(HomeMesh LANGUAGES CXX)

include(CTest)

find_package(Threads REQUIRED)
find_path(ASIO_INCLUDE_DIR asio.hpp
    HINTS ${CMAKE_CURRENT_SOURCE_DIR}/third_party/asio-1.38.2/include
    REQUIRED
)

add_library(hmp_transport
    src/transport/udp/UdpTransport.cpp
)
target_include_directories(hmp_transport
    PUBLIC
        ${CMAKE_CURRENT_SOURCE_DIR}/src/transport/interfaces
        ${CMAKE_CURRENT_SOURCE_DIR}/src/transport/udp
        ${ASIO_INCLUDE_DIR}
)
target_compile_features(hmp_transport PUBLIC cxx_std_23)
target_compile_definitions(hmp_transport PUBLIC ASIO_STANDALONE)
target_link_libraries(hmp_transport PUBLIC Threads::Threads)
if(WIN32)
    target_compile_definitions(hmp_transport PUBLIC _WIN32_WINNT=0x0A00)
    target_link_libraries(hmp_transport PUBLIC ws2_32 mswsock)
endif()

if(BUILD_TESTING)
    set(BUILD_GMOCK OFF CACHE BOOL "" FORCE)
    set(INSTALL_GTEST OFF CACHE BOOL "" FORCE)
    # Use the same MSVC runtime as the rest of the project.
    set(gtest_force_shared_crt ON CACHE BOOL "" FORCE)
    add_subdirectory(third_party/googletest-1.15.2 EXCLUDE_FROM_ALL SYSTEM)
    add_subdirectory(tests)
endif()
