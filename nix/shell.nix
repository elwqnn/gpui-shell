{
  lib,
  mkShell,
  stdenv,

  nixfmt-rfc-style,
  nixd,

  llvmPackages,
  glibc,

  freetype,
  fontconfig,
  libpulseaudio,
  libxkbcommon,
  openssl,
  pkg-config,
  rustToolchain,
  matugen,
  wl-clipboard,
  grim,
  slurp,
  wf-recorder,
  wtype,
  pass,
  gnupg,
  cargo-flamegraph,
  perf,
  heaptrack,
  inferno,
  gum,
  imagemagick,
  mesa,
  vulkan-loader,
  wayland,
  xorg,
  glib,
  atk,
  gtk3,
  cairo,
  pango,
  gdk-pixbuf,
  pipewire,
  systemd,
}:

mkShell rec {
  packages = [
    nixd
    nixfmt-rfc-style

    rustToolchain
    matugen
    wl-clipboard
    grim
    slurp
    wf-recorder
    wtype
    pass
    gnupg

    # Prompts in scripts/ (flamegraph.sh, heaptrack.sh, release.sh).
    gum

    imagemagick # scripts/story-diff.sh

    # Profiling
    cargo-flamegraph # scripts/flamegraph.sh
    perf
    heaptrack # scripts/heaptrack.sh
    inferno # renders heaptrack's folded stacks
  ];

  nativeBuildInputs = [
    pkg-config
    llvmPackages.libclang
  ];

  buildInputs = [
    openssl
    fontconfig
    libxkbcommon
    xorg.libxcb
    xorg.libX11
    wayland
    vulkan-loader
    freetype
    libpulseaudio
    # --

    glib
    atk
    gtk3
    cairo
    pango
    gdk-pixbuf
    pipewire
    systemd
  ];

  env = {
    LD_LIBRARY_PATH = "${lib.makeLibraryPath buildInputs}";
    # Software Vulkan driver for scripts/story-diff.sh.
    LAVAPIPE_ICD = "${mesa}/share/vulkan/icd.d/lvp_icd.${stdenv.hostPlatform.parsed.cpu.name}.json";
    RUST_SRC_PATH = "${rustToolchain}/lib/rustlib/src/rust/library";
    LIBCLANG_PATH = "${llvmPackages.libclang.lib}/lib";
    BINDGEN_EXTRA_CLANG_ARGS = "-isystem ${llvmPackages.libclang.lib}/lib/clang/${lib.versions.major llvmPackages.libclang.version}/include -isystem ${glibc.dev}/include";
  };
}
