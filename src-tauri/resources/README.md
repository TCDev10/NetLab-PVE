# Desktop bundle resources

This folder is intentionally **empty of appliance images**.

Large Proxmox appliance artifacts (`.qcow2`, `.tar.zst`, ~1.5 GB) must **never** be
copied into the Tauri installer. They are obtained at first run via:

1. **Download** — verified SHA-256 stream into the user data directory, or
2. **Import local image** — `import_appliance_image` IPC from a path chosen by the user.

Keep `bundle.resources` empty (or limited to tiny metadata) so installers stay under ~50 MB.
