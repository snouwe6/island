{ pkgs ? import (builtins.getFlake "nixpkgs") { } }:
pkgs.mkShell { packages = with pkgs; [ cargo rustc clippy gcc pkg-config libxkbcommon libinput udev ]; }
