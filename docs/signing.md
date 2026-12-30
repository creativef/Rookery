# Signing Rookery so the Keychain keeps trusting it

Rookery is signed on this Mac only. Without a fixed certificate, macOS treats
every rebuild as a new app and asks again before it hands over a saved key
(OpenRouter, DeepSeek). With a certificate named "Rookery Local", every build
is the same app to macOS, so you choose Always Allow once and it stays.

One time, about two minutes:

1. Open Keychain Access (Spotlight: "Keychain Access").
2. Menu: Keychain Access > Certificate Assistant > Create a Certificate…
3. Name: `Rookery Local`. Identity Type: Self Signed Root.
   Certificate Type: Code Signing. Click Create, then Continue and Done.
4. Close Keychain Access.

That's all. The next `sh scripts/make-app.sh` signs with it. The first time a
build signed this way reads a key, macOS asks once more: type your Mac login
password and choose Always Allow. After that, rebuilds don't ask.

To undo: delete the "Rookery Local" certificate in Keychain Access (login
keychain, My Certificates). Builds go back to ad-hoc signing.

Nothing leaves this Mac: no Apple account, no notarizing, no upload.
