#!/bin/sh
# Stands in for an FFmpeg whose video encoder holds every picture before it
# reads any sound: all of fd 3, then all of fd 4. Shell built-ins only, since
# the encoder starts it with a cleared environment.
while IFS= read -r _ <&3; do :; done
while IFS= read -r _ <&4; do :; done
