# Throwaway [DEBUG-oc7e]: 25 plain runs, then 8 rounds of 4 at once.
T=/c/pk-trace
bin=$(find "$PWD/target/debug" -name 'e2e_opencode-*.exe' -printf '%T@ %p\n' | sort -rn | head -1 | cut -d' ' -f2-)
[ -x "$bin" ] || { echo "no test binary"; exit 1; }
echo "binary $bin"
cd server
one() { "$bin" --nocapture > "$T/$1.log" 2>&1; echo $? > "$T/$1.exit"; }
began=$SECONDS
report() {
  code=$(cat "$T/$1.exit"); echo "$1 exit=$code at ${SECONDS}s"
  [ "$code" = 0 ] && return
  s=$(grep -o 'ses_[A-Za-z0-9]*' "$T/$1.log" | head -1)
  echo "RED $1 session=$s"; grep -a "panicked" -A2 "$T/$1.log" | cut -c1-300
  echo "--- trace of its hooks"
  for pid in $(grep -a "$s" "$T/trace.log" | awk '{print $4}' | sort -u); do grep -a " $pid " "$T/trace.log" | cut -c1-1200; done
  echo "---"
}
one first; report first; cat "$T/first.log"
grep -q "1 passed\|no files" "$T/first.log" && [ -s "$T/trace.log" ] || { echo "the first run did not run the test"; exit 1; }
for i in $(seq 1 40); do [ $((SECONDS-began)) -gt 480 ] && break; one plain-$i; report plain-$i; done
for i in $(seq 1 8); do
  [ $((SECONDS-began)) -gt 840 ] && break
  for j in 1 2 3 4; do one load-$i-$j & done; wait
  for j in 1 2 3 4; do report load-$i-$j; done
done
echo "plain: $(cat $T/plain-*.exit | grep -vc '^0$') red of $(ls $T/plain-*.exit | wc -l)"
echo "load: $(cat $T/load-*.exit | grep -vc '^0$') red of $(ls $T/load-*.exit | wc -l)"
echo "hooks started: $(grep -c 'hook start' $T/trace.log)"
echo "every failed step:"; grep -a "FAILED\|write record Err\|err=Some" "$T/trace.log" | cut -c1-900 | head -80
