#!/usr/bin/env bash
# Compila a referência C++ dentro do WSL (Ubuntu). Executar como root.
set -euo pipefail
dpkg -l | awk '/webrtc-audio/ {print $2, $3}'
dpkg -L libwebrtc-audio-processing-dev | grep -E '\.pc$|/audio_processing\.h$'
PC=$(basename "$(dpkg -L libwebrtc-audio-processing-dev | grep -E '\.pc$' | head -1)" .pc)
echo "pkg-config: $PC"
mkdir -p /root/aecref
cp "$(dirname "$0")/aecref.cc" /root/aecref/
cd /root/aecref
g++ -O2 -std=c++17 -include cstring aecref.cc -o aecref $(pkg-config --cflags --libs "$PC")
ls -la aecref
