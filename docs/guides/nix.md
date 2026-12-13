# Install `vt` with Nix

The flake builds `vt` on **x86_64 Linux**, including NixOS. It installs the CLI, not Docker; Chrome ships inside the `vt` Docker image. For Linux ARM64, use the [release archive](../../README.md#platforms) and enable amd64 emulation.

## 1. Prepare Docker and Nix

On NixOS, enable Docker and grant your user access in your NixOS configuration (replace `your-user`):

```nix
virtualisation.docker.enable = true;
users.users."your-user".extraGroups = [ "docker" ];
nix.settings.experimental-features = [ "nix-command" "flakes" ];
```

Add `docker` to any existing `extraGroups` list rather than replacing it. Apply with `sudo nixos-rebuild switch` (using your normal configuration arguments) and log out and back in. Docker group membership grants root-equivalent access; only add trusted users. On other Linux distributions, install Docker separately and enable `nix-command` and `flakes` in your Nix configuration.

```bash
docker version
```

## 2. Install and check `vt`

```bash
nix profile install github:monforje/vt/v0.2.0
vt --version
vt doctor
vt shot http://localhost:3000  # Replace with the URL of your running app
```

Make sure your Nix profile's `bin` directory is on `PATH` if `vt` is not found. To try the same version without installing it, run `nix run github:monforje/vt/v0.2.0 -- --version`. Replace the tag to select a different release.

## 3. Connect an agent (optional)

From your project root, run `vt setup --agent agents --project` to share the skill with compatible agents. See [Agent Setup](../../README.md#agent-setup) for other install locations.
