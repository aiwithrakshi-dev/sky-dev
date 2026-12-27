#!/bin/bash
# Records the voices of a Mac calling Sky-Dev, for crates/wake/tests/real.rs. A Mac has
# voices from India, too.
#
#   record-names.sh FOLDER
set -euo pipefail

folder=$1
mkdir -p "$folder"
: > "$folder/list.tsv"
voices=$(say -v '?')
echo "$voices" | grep -E 'en_IN|hi_IN|kn_IN' || echo 'No voice from India'

# The name of a voice for a language, which may have spaces in it. The first ones for
# English are jokes, so one of these is taken if it is there.
voice_for() {
  echo "$voices" | sed 's/ *#.*//' | awk -v place="$1" '
    $NF != place { next }
    { sub(/ +[^ ]+$/, "") }
    /^(Samantha|Daniel|Rishi|Lekha|Soumya)$/ { found = $0; exit }
    first == "" { first = $0 }
    END { print (found == "" ? first : found) }'
}

# record LANGUAGE TEXT WORD yes|no
count=0
record() {
  local voice
  voice=$(voice_for "$1")
  if [ -z "$voice" ]; then return; fi
  count=$((count + 1))
  say -v "$voice" -o "$folder/$1-$count.wav" --file-format=WAVE --data-format=LEI16@16000 "$2"
  printf '%s\t%s\t%s\n' "$1-$count.wav" "$3" "$4" >> "$folder/list.tsv"
}

for language in en_US en_GB en_IN; do
  record $language 'Hey Jarvis.' 'Hey Jarvis' yes
  record $language 'Hey Jarvis, open the calculator.' 'Hey Jarvis' yes
  record $language 'Open Jarvis.' 'open Jarvis' yes
  record $language 'Hey Lakshmi, please play some music.' 'Hey Lakshmi' yes
  record $language 'Hey there, how are you today?' 'Hey Jarvis' no
  record $language 'The service was slow, and everybody was nervous about the harvest.' 'Hey Jarvis' no
done
record hi_IN 'हे जार्विस, कैलकुलेटर खोलो।' 'हे जार्विस' yes
record hi_IN 'हे शक्ति, आज मौसम कैसा है?' 'हे शक्ति' yes
record hi_IN 'हे गणेश।' 'हे गणेश' yes
record hi_IN 'आज मौसम बहुत अच्छा है, इसलिए हम बाहर जा रहे हैं।' 'हे जार्विस' no
record kn_IN 'ಹೇ ಜಾರ್ವಿಸ್, ಕ್ಯಾಲ್ಕುಲೇಟರ್ ತೆರೆ.' 'ಹೇ ಜಾರ್ವಿಸ್' yes
record kn_IN 'ಹೇ ಶಕ್ತಿ, ಇಂದು ಹವಾಮಾನ ಹೇಗಿದೆ?' 'ಹೇ ಶಕ್ತಿ' yes
record kn_IN 'ಹೇ ಗಣೇಶ್.' 'ಹೇ ಗಣೇಶ್' yes
record kn_IN 'ಇಂದು ಹವಾಮಾನ ತುಂಬಾ ಚೆನ್ನಾಗಿದೆ, ಆದ್ದರಿಂದ ನಾವು ಹೊರಗೆ ಹೋಗುತ್ತಿದ್ದೇವೆ.' 'ಹೇ ಜಾರ್ವಿಸ್' no
echo "$count recordings"
