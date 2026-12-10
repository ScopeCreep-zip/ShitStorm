# Builds Piper's espeak-ng bridge against the system espeak-ng.
#
# Replaces Piper 1.9.0's CMakeLists.txt, which clones and builds its own
# espeak-ng; a Nix build has no network. nixpkgs makes the same change to
# Piper 1.8.0 (pkgs/by-name/pi/piper-tts/cmake-system-libs.patch). 1.9.0 moved
# the module from src/piper to src/piper_tts, so that patch no longer applies.
cmake_minimum_required(VERSION 3.26)
project(piper LANGUAGES C CXX)

set(UCD_STATIC_LIB "" CACHE FILEPATH "Path to libucd.a of the system espeak-ng")

# scikit-build forwards the Python_* variables.
find_package(Python COMPONENTS Development.Module Development.SABIModule REQUIRED)
find_package(PkgConfig REQUIRED)
pkg_check_modules(ESPEAKNG REQUIRED espeak-ng)

add_library(espeakbridge MODULE
    src/piper_tts/espeakbridge.c
)
target_include_directories(espeakbridge PRIVATE
    ${ESPEAKNG_INCLUDE_DIRS}
)
target_link_directories(espeakbridge PRIVATE
    ${ESPEAKNG_LIBRARY_DIRS}
)
target_link_libraries(espeakbridge PRIVATE
    Python::SABIModule
    ${ESPEAKNG_LIBRARIES}
    ${UCD_STATIC_LIB}
)
set_target_properties(espeakbridge PROPERTIES
    PREFIX ""
)

install(TARGETS espeakbridge
    LIBRARY DESTINATION .
    RUNTIME DESTINATION .
)
