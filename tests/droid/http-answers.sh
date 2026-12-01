#!/bin/bash
# Send a fixed list of harmless requests to a droid server and print one line per request:
#   PATH <tab> STATUS <tab> BODY
# Head and sound only — nothing here drives the wheels. Used to compare two servers, and a
# server against answers saved earlier (tests/data/droid/http-*.tsv).
#   tests/droid/http-answers.sh PORT
port="$1"
ask() { printf '%s\t' "$1"; curl -s -m 5 -o /tmp/http-answers.$$ -w '%{http_code}\t' "http://127.0.0.1:$port$1"; cat /tmp/http-answers.$$; echo; }
connected="$(curl -s -m 2 "http://127.0.0.1:$port/status" | grep -c '"connected":true')"
echo "# connected=$connected"
for path in \
  "/status" "/macros" "/speed?all=120" "/speed?left=10&head=30" "/speed" "/speed?left=300" "/speed?speed=150" \
  "/flag?v=42" "/flag?v=00" "/flag?v=7" "/flag" \
  "/macro/save?name=t1&steps=hl:400%2Bsnd:1:3,hc" "/macro/save?name=&steps=fw:100" "/macro/save?name=t2&steps=xx" \
  "/macro/save?name=t2&steps=fw:1000@0,rt@500" "/macro/save?name=t3&steps=hl:400@0,hr:400@200" "/macro/save?name=caf%C3%A9+au+lait&steps=hc" \
  "/macros" "/macro/delete?name=t1" "/macro/delete?name=zz" "/macro/delete" \
  "/working?on=1&ttl=30" "/working?on=0" "/working?on=1&ttl=2" "/working?on=0" \
  "/nothing" "/stop" "/macro%2Fdelete?name=t2" \
  "/sound?bank=1&track=1" "/sound?bank=12&track=1" "/sound" "/volume?v=40" "/volume?v=300" "/volume?v=100" \
  "/center" "/center?speed=x" "/notify?event=yes" "/notify?event=yes" "/notify?event=bad%20name" "/notify?event=made-up" "/notify" \
  "/macro/run?steps=hl:400" "/macro/run?steps=nope" "/macro/run?name=missing" "/raw?hex=zz" "/raw" \
  "/move?dir=q&ms=300" "/move?dir=z" "/move?dir=q&ms=0" "/stop" "/status"
do ask "$path"; sleep 0.3; done
# A droid that was switched on while this ran has answered some of the requests: say so, so
# that the answers are not taken for those of a server without a droid.
echo "# connected-after=$(curl -s -m 2 "http://127.0.0.1:$port/status" | grep -c '"connected":true')"
rm -f /tmp/http-answers.$$
