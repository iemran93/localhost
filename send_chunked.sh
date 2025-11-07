#!/bin/bash
cat <<EOF | nc 127.0.0.1 8000
POST /upload HTTP/1.1
Host: localhost:8000
Transfer-Encoding: chunked
Content-Type: text/plain

4
Wiki
5
pedia
0

EOF
