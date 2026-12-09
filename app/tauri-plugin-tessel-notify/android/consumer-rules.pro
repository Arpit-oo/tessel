# The plugin class is created by reflection from its name (Rust `register_android_plugin`); its
# @Command methods are found by reflection. Tauri's own consumer rules keep @TauriPlugin classes
# and @Command methods; this also keeps the service/receiver names the manifest references and
# the @InvokeArg classes Jackson fills.
-keep class dev.tessel.notify.** { *; }
