add_executable(hmp_transport_tests
    transport/UdpTransportTest.cpp
)
target_link_libraries(hmp_transport_tests PRIVATE hmp_transport GTest::gtest_main)
add_test(NAME hmp_transport_tests COMMAND hmp_transport_tests)
