# The NDI helper of ADR 0013. Built only with the NDI SDK:
#   NDI_SDK_DIR=/path/to/NDI_SDK cargo xtask ndi-helper
# The SDK and its headers are never committed here, and the main build never reads this folder.
# The helper loads the NDI runtime at run time (Processing.NDI.DynamicLoad.h), so it starts
# without the runtime and can tell AnyPlay that the runtime is missing.
cmake_minimum_required(VERSION 3.20)
project(anyplay-ndi CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

if(NOT NDI_SDK_DIR)
  message(FATAL_ERROR "Set NDI_SDK_DIR to the folder of the NDI SDK.")
endif()

if(WIN32)
  set(SDK_INCLUDE "${NDI_SDK_DIR}/Include")
elseif(APPLE)
  set(SDK_INCLUDE "${NDI_SDK_DIR}/include")
else()
  message(FATAL_ERROR "The helper builds on macOS and Windows only.")
endif()

add_executable(anyplay-ndi src/main.cpp)
target_include_directories(anyplay-ndi PRIVATE "${SDK_INCLUDE}")
if(APPLE)
  target_link_libraries(anyplay-ndi PRIVATE dl)
endif()
