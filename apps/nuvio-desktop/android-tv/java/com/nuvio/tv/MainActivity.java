package com.nuvio.tv;

import android.app.NativeActivity;

/**
 * Hovedaktiviteten på Android TV. Al UI og logik ligger i Rust-biblioteket
 * (nuvio_desktop_lib), som NativeActivity indlæser og starter med android_main.
 */
public class MainActivity extends NativeActivity {
}
