---
title: Installation
description: How to install GPUi Shell on NixOS and on other distributions.
---

GPUi Shell is packaged as a Nix flake for NixOS. On another distribution, such
as Arch Linux, [build it from source](#without-nixos).

## Try it out

You can try GPUi Shell without installing it:

```bash
nix run github:andre-brandao/gpui-shell
```

To run with arguments (e.g., open launcher with pre-filled text):

```bash
nix run github:andre-brandao/gpui-shell -- --input "search term"
```

## Permanent Installation

### 1. Add the flake input

In your `flake.nix`:

```nix
{
  inputs = {
    # ...
    shell = {
      url = "github:andre-brandao/gpui-shell";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };
}
```

### 2. Install the package

Add it to your Home Manager packages or `environment.systemPackages`:

```nix
# Home Manager
home.packages = [
  inputs.shell.packages.${pkgs.system}.default
];

# Or system-wide
environment.systemPackages = [
  inputs.shell.packages.${pkgs.system}.default
];
```

### 3. Compositor configuration

### Niri

In your Niri config:

```kdl
spawn-at-startup "gpuishell"

binds {
    Mod+Return hotkey-overlay-title="Open Launcher" { spawn "gpuishell"; }
}
```

### Hyprland

In your Hyprland config, in Lua (Hyprland 0.55 and later):

```lua
hl.on("hyprland.start", function () hl.exec_cmd("gpuishell") end)
hl.bind("SUPER + Return", hl.dsp.exec_cmd("gpuishell"))
```

Or in hyprlang, which Hyprland 0.57 no longer reads:

```ini
exec-once = gpuishell
bind = $mainMod, Return, exec, gpuishell
```

### 4. Configuration

On first launch, a short commented config file is created at `~/.config/gpuishell/config.toml`. Edit it to customize the shell. See the [Configuration Reference](/gpui-shell/reference/configuration/) for details.

For example, to change bar widget positions:

```toml
[bar]
position = "top"
start = ["LauncherBtn", "Workspaces"]
center = ["Clock"]
end = ["Systray", "Battery", "Settings"]
```

## Without NixOS

Do not use the Nix package on another distribution. The shell starts and answers
commands, but it can show no surface: a program from Nix cannot always load the
graphics driver of the system. `gpuishell` then prints
`Failed to create surface`.

Build the shell from source instead. On Arch Linux:

```bash
# To build
sudo pacman -S --needed base-devel git rustup clang fontconfig freetype2 openssl libpipewire libpulse libxkbcommon
# To run
sudo pacman -S --needed vulkan-icd-loader wayland grim slurp wf-recorder wl-clipboard wtype matugen

git clone https://github.com/andre-brandao/gpui-shell
cd gpui-shell
cargo build --release --locked -p gpuishell
sudo install -Dm755 target/release/gpuishell /usr/local/bin/gpuishell
```

You also need the Vulkan driver of your graphics card: `vulkan-radeon`,
`vulkan-intel` or `nvidia-utils`. The other optional tools are the same as on
NixOS: `pass` for the passwords and `tesseract` for the text of the screen.

Then continue with the [compositor](#3-compositor-configuration). To update, run
`git pull` and the last two commands again, and restart the shell.

## Use as the only shell

GPUi Shell draws the bar, the dock, the launcher, the panels, the on-screen
display and the notifications. To use it in place of another shell:

1. Stop the other shell and remove it from the autostart of the compositor.
   Stop its notification daemon too (for example dunst, mako or swaync): only
   one program can receive the notifications.
2. On Hyprland, add the layer rule below.
3. Start a polkit agent, such as `hyprpolkitagent`. The shell has none, and
   without one a program cannot ask for your password.
4. Run hypridle with a lock command. **Lock** in the control center asks the
   session to lock, and hypridle starts the locker. See
   [Power actions](/gpui-shell/reference/control-center/#power-actions).

   ```ini
   # ~/.config/hypr/hypridle.conf
   general {
       lock_cmd = pidof hyprlock || hyprlock
   }
   ```

5. Install `awww` to set wallpapers from the launcher. The shell starts its
   daemon.
6. Bind the keys.

### Layer rule

The shell animates its own surfaces. Hyprland also animates each layer that
opens, closes or changes its size, so without this rule each surface moves
twice. In Lua:

```lua
hl.layer_rule({
    name = "gpuishell-no-anim",
    match = { namespace = "^(bar|dock|frame|frame-exclusion|osd|recording-pulse|notification-popup|launcher|calendar|control-center|notification-center|mpris-panel|systray-menu|dock-context-menu)$" },
    no_anim = true,
})
```

In hyprlang (Hyprland 0.53 and 0.54):

```ini
layerrule = no_anim on, match:namespace ^(bar|dock|frame|frame-exclusion|osd|recording-pulse|notification-popup|launcher|calendar|control-center|notification-center|mpris-panel|systray-menu|dock-context-menu)$
```

Other programs also use names such as `launcher`, `bar` and `dock`. The rule
stops their layer animations too, and a rule that you wrote for another shell
can match a surface of this one.

Niri does not animate layers, so it needs no rule.

### Key binds

Each command talks to the running shell. The
[command line reference](/gpui-shell/reference/configuration/#command-line)
lists every `--toggle` name. These add to the launcher bind of the
[Hyprland](#hyprland) section. In Lua:

```lua
hl.bind("SUPER + V", hl.dsp.exec_cmd("gpuishell --input ';clip '"))
hl.bind("SUPER + A", hl.dsp.exec_cmd("gpuishell --toggle control-center"))
hl.bind("SUPER + N", hl.dsp.exec_cmd("gpuishell --toggle notification-center"))
hl.bind("Print", hl.dsp.exec_cmd("gpuishell --toggle screenshot"))
hl.bind("SUPER + Print", hl.dsp.exec_cmd("gpuishell --toggle scan-qr"))
hl.bind("SUPER + SHIFT + R", hl.dsp.exec_cmd("gpuishell --toggle record-region"))
```

The on-screen display follows each change of the volume and the brightness, so
the volume and brightness keys need no command of the shell.
