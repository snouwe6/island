# Everything needed to build and test the island: `nix-shell`.
{ pkgs ? import (builtins.getFlake "nixpkgs") { } }:
pkgs.mkShell {
  packages = with pkgs; [
    cargo rustc clippy rustfmt gcc pkg-config
    libxkbcommon libinput udev
    # for the tests on a hidden screen, see tests/README.md
    (python3.withPackages (p: [ p.dbus-fast p.python-dbusmock p.dbus-python ])) dbus grim wtype wlrctl pulseaudio alacritty
    fontconfig
  ];
  # The same fonts on every computer, for the tests with other scripts and emoji.
  FONTCONFIG_FILE = pkgs.makeFontsConf {
    fontDirectories = with pkgs; [ noto-fonts noto-fonts-cjk-sans noto-fonts-color-emoji dejavu_fonts ];
  };
}
