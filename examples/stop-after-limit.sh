#!/bin/sh
# stop-after-limit.sh · corta la noche en cuanto un agente choca con un límite, para no gastar
# una ventana de cuota recién reseteada.
#
# sleepytoken llama a este comando antes de la noche, antes de cada tarea y cada 60 s mientras un
# agente trabaja, y espera un JSON en stdout: {"stop": false} para seguir, {"stop": true} para
# parar ese agente y guardar el checkpoint. Con esto, un reset a mitad de noche no reanuda nada:
# el primer límite termina la noche de ese agente.
#
# Lee la carpeta de salida del config que sleepytoken le pasa en SLEEPYTOKEN_CONFIG (o, si no
# está, de ~/.sleepytoken/config.toml). Instalación: copiar a ~/.sleepytoken/stop-after-limit.sh,
# dar permiso de ejecución y, en la config, apuntar a él desde cada agente que deba respetarlo:
#   [stops.no-reset]
#   command = ["~/.sleepytoken/stop-after-limit.sh"]
#   [agents.claude]
#   stop = "no-reset"
set -eu

# The config sleepytoken loaded: it exports SLEEPYTOKEN_CONFIG, which also covers a --config
# outside the default folder. Without it, fall back to the usual places.
cfg="${SLEEPYTOKEN_CONFIG:-}"
if [ -z "$cfg" ] || [ ! -f "$cfg" ]; then
  root="${SLEEPYTOKEN_HOME:-$HOME/.sleepytoken}"
  cfg="$root/config.toml"
fi
out=""
if [ -f "$cfg" ]; then
  out=$(sed -n 's/^[[:space:]]*out[[:space:]]*=[[:space:]]*"\(.*\)"/\1/p' "$cfg" | head -1)
fi
case "$out" in
  "~/"*) out="$HOME/${out#\~/}" ;;
  "") out="$HOME/sleepytoken" ;;
esac

log=$(ls -1dt "$out"/*/events.jsonl 2>/dev/null | head -1 || true)
if [ -n "$log" ] && grep -q '"kind":"limit"' "$log" 2>/dev/null; then
  printf '{"stop": true}\n'
else
  printf '{"stop": false}\n'
fi
