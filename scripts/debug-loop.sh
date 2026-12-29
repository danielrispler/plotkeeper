# Throwaway [DEBUG-oc7e]: rounds of 4 at once, as shipped (`base`) and with the hook started out of OpenCode's tree (`detach`).
T=/c/pk-trace
bin=$(find "$PWD/target/debug" -name 'e2e_opencode-*.exe' -printf '%T@ %p\n' | sort -rn | head -1 | cut -d' ' -f2-)
[ -x "$bin" ] || { echo "no test binary"; exit 1; }
cd server
one() { "$bin" --nocapture > "$T/$1.log" 2>&1; echo $? > "$T/$1.exit"; }
began=$SECONDS
one first; cat "$T/first.log"
grep -q "1 passed\|no files" "$T/first.log" && [ -s "$T/trace.log" ] || { echo "the first run did not run the test"; exit 1; }
rounds() {
  for i in $(seq 1 "$2"); do
    [ $((SECONDS-began)) -gt "$3" ] && break
    for j in 1 2 3 4; do one $1-$i-$j & done; wait
  done
  sleep 3; mv "$T/trace.log" "$T/trace-$1.log"
  echo "$1: $(cat $T/$1-*.exit | grep -vc '^0$') red of $(ls $T/$1-*.exit | wc -l)"
  echo "$1: end hooks begun $(grep -c 'take .*name=Stop' $T/trace-$1.log), with an end tree $(grep -c 'hook trees.*end=Some' $T/trace-$1.log)"
  grep -a "FAILED\|record Err\|err=Some" "$T/trace-$1.log" | cut -c1-400
}
rm "$T/trace.log"
rounds base 8 360
export PLOTKEEPER_DEBUG_DETACH=1
rounds detach 16 800
