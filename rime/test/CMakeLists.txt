set(EXECUTABLE_OUTPUT_PATH ${PROJECT_BINARY_DIR}/test)

add_executable(alpha_input_smoke_test alpha_input_smoke_test.cc)
target_link_libraries(alpha_input_smoke_test
  ${alpha_input_library}
  $<$<TARGET_EXISTS:Rime::rime>:Rime::rime>
  $<$<NOT:$<TARGET_EXISTS:Rime::rime>>:${rime_library}>)
if(BUILD_SHARED_LIBS)
  target_compile_definitions(alpha_input_smoke_test PRIVATE RIME_IMPORTS)
endif(BUILD_SHARED_LIBS)

set(alpha_input_smoke_test_executable ${EXECUTABLE_OUTPUT_PATH}/alpha_input_smoke_test)
add_test(alpha_input_smoke_test ${alpha_input_smoke_test_executable})
