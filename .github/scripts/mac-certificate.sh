#!/bin/bash
# Puts the certificate for signing into a keychain of its own, and tells the steps
# after this one which one it is. It comes as Base64 in APPLE_CERTIFICATE, with its
# password in APPLE_CERTIFICATE_PASSWORD.
#
#   mac-certificate.sh --pretend
#       Makes one for a test. No Mac trusts it.
set -euo pipefail
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT

if [ "${1:-}" = --pretend ]; then
  APPLE_CERTIFICATE_PASSWORD=$(uuidgen)
  # The one that comes with macOS writes files that the keychain can read.
  /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 2 -subj "/CN=Only a test of Sky-Dev" \
    -addext keyUsage=critical,digitalSignature -addext extendedKeyUsage=critical,codeSigning \
    -keyout "$folder/key.pem" -out "$folder/certificate.pem" 2>/dev/null
  /usr/bin/openssl pkcs12 -export -inkey "$folder/key.pem" -in "$folder/certificate.pem" \
    -out "$folder/certificate.p12" -passout "pass:$APPLE_CERTIFICATE_PASSWORD"
  APPLE_CERTIFICATE=$(base64 -i "$folder/certificate.p12")
fi

printf %s "$APPLE_CERTIFICATE" | base64 --decode > "$folder/certificate.p12"
# A release has a real one and one for the test of the update.
keychain="$RUNNER_TEMP/$(basename "$folder").keychain-db"
password=$(uuidgen)
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 7200 "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$folder/certificate.p12" -k "$keychain" -P "$APPLE_CERTIFICATE_PASSWORD" \
  -T /usr/bin/codesign -T /usr/bin/security
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" > /dev/null
# Beside the keychains that are there already.
security list-keychains -d user -s "$keychain" $(security list-keychains -d user | tr -d '"')

identity=$(security find-identity -p codesigning "$keychain" | awk '/^ *1\)/ { print $2; exit }')
[ -n "$identity" ] || { echo "There is no certificate for signing in APPLE_CERTIFICATE" >&2; exit 1; }
security find-identity -p codesigning "$keychain" | sed -n 's/^ *1) [0-9A-F]* /Signs as /p' | head -1
echo "APPLE_SIGNING_IDENTITY=$identity" >> "$GITHUB_ENV"
