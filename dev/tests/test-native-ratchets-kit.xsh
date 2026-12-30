use ci_native_program as native_program

test test_installed_native_ratchet_receipt_binds_route_and_package {
  native_program.check_kit_receipt_control()
}
