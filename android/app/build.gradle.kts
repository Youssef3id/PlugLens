plugins { id("com.android.application") }

android {
    namespace = "dev.pluglens.app"
    compileSdk { version = release(37) }

    defaultConfig {
        applicationId = "dev.pluglens.app"
        // The oldest with TLS 1.3, which the PC asks for, and with the sound of other apps.
        minSdk = 29
        targetSdk = 36
        versionCode = 1
        versionName = "1.0.0"
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    // JSON on the test computer; Android has its own.
    testOptions { unitTests.isReturnDefaultValues = true }
}

dependencies {
    // Reads the QR code.
    implementation("com.google.zxing:core:3.5.4")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
}
