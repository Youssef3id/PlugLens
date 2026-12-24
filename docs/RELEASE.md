# Publishing a version

GitHub builds everything: the PC app, `PlugLens.apk`, `PlugLens.ipa`, the two install scripts and
their checksums.

## Once: the Android key

Android only updates an app that is signed with the same key. **Keep a copy of the key and its
password somewhere safe.** Without them nobody can update, only remove and install again.

```
keytool -genkeypair -keystore ~/pluglens.jks -alias pluglens -keyalg RSA -keysize 4096 -validity 20000 -dname CN=PlugLens
base64 -w0 ~/pluglens.jks | gh secret set ANDROID_KEYSTORE
gh secret set ANDROID_KEYSTORE_PASSWORD
```

## Every version

1. Raise the version in `Cargo.toml`, `android/app/build.gradle.kts` (`versionName`, and `versionCode`
   by one) and `ios/project.yml` (`MARKETING_VERSION`).
2. Try it: GitHub > Actions > Release > Run workflow. It builds the files without publishing them.
3. Publish: `git tag v1.0.0 && git push origin v1.0.0`
