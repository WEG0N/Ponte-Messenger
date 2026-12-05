#!/usr/bin/env bash
# Pipeline completo antes de publicar: formatação, testes da interface, clippy, testes do workspace, proptests e o
# app em release com o teste de fumaça. Uso (Git Bash, da raiz): bash tools/pipeline.sh > target/logs/<nome>.log 2>&1
#
# O app em release (o binário publicado, LTO thin) é a etapa mais longa (~8 min depois de uma mudança no núcleo).
# Por isso ele compila em paralelo com o resto: o cargo trava por pasta de perfil (target/debug e target/release),
# então um não espera o outro. Os proptests de 10 000 casos rodam com os binários de teste do passo
# do workspace (perfil dev, dependências com opt-level 1): nenhuma compilação a mais, quase o mesmo tempo do release
# e com as checagens de overflow ligadas. Medido em 2026-12-04: 1650 s em sequência e com LTO completo; 1060 s em
# paralelo.
#
# Cada etapa imprime `<nome>_exit=<código>` e a duração; no fim, `pipeline_exit` (0 = tudo certo) e `seconds`.
# O teste de fumaça precisa do Ponte fechado (o app só abre uma vez).

cd "$(dirname "$0")/.." || exit 1
ROOT="$(pwd)"
export PATH="$ROOT/tools/strawberry-perl/perl/bin:$USERPROFILE/.cargo/bin:/c/Program Files (x86)/Microsoft Visual Studio/18/BuildTools/Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin:$PATH"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$(cygpath -w "$ROOT/target")}"
LOGS="$ROOT/target/logs"
mkdir -p "$LOGS"
START=$SECONDS
FAILED=0

step() { # step <nome> <código> <início>
  echo "$1_exit=$2 ($(($SECONDS - $3)) s)"
  [ "$2" = 0 ] || FAILED=1
}

echo "== fmt"
t=$SECONDS
rc=0
for p in ponte-core-domain ponte-store ponte-sync ponte-transcribe ponte-audio ponte-video ponte-wa-adapter ponte-wa-engine-sim ponte-desktop; do
  cargo fmt -p $p || rc=1
done
step fmt $rc $t

# A interface compilada (apps/desktop/dist) entra no app e precisa existir antes do clippy e dos testes do app; a
# compilação dela esvazia a pasta, então roda antes de tudo, e o build do app em release não a refaz.
echo "== interface"
t=$SECONDS
(cd apps/desktop && npm run build 2>&1 | grep -E "error|built in|✓ built" | tail -3; exit "${PIPESTATUS[0]}")
step interface $? $t

echo "== release (em paralelo, log em target/logs/pipeline-release.log)"
RT=$SECONDS
(cd apps/desktop && npx tauri build --no-bundle --config '{"build":{"beforeBuildCommand":"node -e 0"}}' > "$LOGS/pipeline-release.log" 2>&1; echo $? > "$LOGS/pipeline-release.exit") &
RELEASE=$!

echo "== vitest"
t=$SECONDS
(cd apps/desktop && npx vitest run 2>&1 | grep -E "Tests|FAIL|×|Error|Unhandled|Timeout"; exit "${PIPESTATUS[0]}")
step vitest $? $t

echo "== clippy"
t=$SECONDS
cargo clippy --workspace --all-targets -- -D warnings 2>&1 | grep -E "^(error|warning)|^ *--> " | head -40
step clippy "${PIPESTATUS[0]}" $t

# Os proptests rodam aqui só com poucos casos (só para ver que compilam e passam); os 10 000 vêm na etapa própria.
echo "== workspace"
t=$SECONDS
PONTE_PROPTEST_CASES=50 cargo test --workspace --no-fail-fast 2>&1 | grep -E "test result: FAILED|^failures:|panicked|^error|^    [a-z_:]+$" | head -60
step workspace "${PIPESTATUS[0]}" $t

echo "== proptest 10k"
t=$SECONDS
PONTE_PROPTEST_CASES=10000 cargo test -p ponte-sync --test convergence 2>&1 | grep -E "test result|FAILED|minimal|^error"
a=${PIPESTATUS[0]}
PONTE_PROPTEST_CASES=2000 cargo test -p ponte-sync --test lid_merge 2>&1 | grep -E "test result|FAILED|minimal|^error"
b=${PIPESTATUS[0]}
step prop $((a + b)) $t

echo "== release (esperando)"
wait $RELEASE
grep -E "^error|Built" "$LOGS/pipeline-release.log"
step release "$(cat "$LOGS/pipeline-release.exit" 2>/dev/null || echo 1)" $RT

echo "== smoke"
t=$SECONDS
if [ -f "$LOGS/pipeline-release.exit" ] && [ "$(cat "$LOGS/pipeline-release.exit")" = 0 ]; then
  powershell -NoProfile -ExecutionPolicy Bypass -File tools/smoke.ps1 -Exe "$CARGO_TARGET_DIR\\release\\ponte.exe" -Engine sim 2>&1 | tail -3
  step smoke "${PIPESTATUS[0]}" $t
else
  step smoke 1 $t
fi

echo "== visual"
t=$SECONDS
if [ -f "$LOGS/pipeline-release.exit" ] && [ "$(cat "$LOGS/pipeline-release.exit")" = 0 ]; then
  powershell -NoProfile -ExecutionPolicy Bypass -File tools/visual.ps1 -Exe "$CARGO_TARGET_DIR\\release\\ponte.exe" 2>&1 | tail -12
  step visual "${PIPESTATUS[0]}" $t
else
  step visual 1 $t
fi

echo "pipeline_exit=$FAILED"
echo "seconds=$(($SECONDS - START))"
exit $FAILED
