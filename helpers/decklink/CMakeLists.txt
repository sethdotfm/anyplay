# The DeckLink helper of ADR 0013. Built only with the Blackmagic SDK:
#   DECKLINK_SDK_DIR=/path/to/Blackmagic_DeckLink_SDK cargo xtask decklink-helper
# The SDK and its headers are never committed here, and the main build never reads this folder.
cmake_minimum_required(VERSION 3.20)
project(anyplay-decklink CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

if(NOT DECKLINK_SDK_DIR)
  message(FATAL_ERROR "Set DECKLINK_SDK_DIR to the folder of the Blackmagic DeckLink SDK.")
endif()

if(WIN32)
  set(SDK_INCLUDE "${DECKLINK_SDK_DIR}/Win/include")
  set(SDK_SOURCES "${SDK_INCLUDE}/DeckLinkAPI_i.c")
  set_source_files_properties(${SDK_SOURCES} PROPERTIES LANGUAGE CXX)
elseif(APPLE)
  set(SDK_INCLUDE "${DECKLINK_SDK_DIR}/Mac/include")
  set(SDK_SOURCES "${SDK_INCLUDE}/DeckLinkAPIDispatch.cpp")
else()
  message(FATAL_ERROR "The helper builds on macOS and Windows only.")
endif()

add_executable(anyplay-decklink src/main.cpp ${SDK_SOURCES})
target_include_directories(anyplay-decklink PRIVATE "${SDK_INCLUDE}")
if(WIN32)
  target_link_libraries(anyplay-decklink PRIVATE ole32 oleaut32)
elseif(APPLE)
  find_library(CORE_FOUNDATION CoreFoundation)
  target_link_libraries(anyplay-decklink PRIVATE ${CORE_FOUNDATION})
endif()
