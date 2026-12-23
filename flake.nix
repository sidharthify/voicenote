{
  description = "Soundboard that plays clips into a virtual microphone";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      nativeBuildInputs = [ pkgs.cmake pkgs.pkg-config pkgs.rustPlatform.bindgenHook ];
      buildInputs = [ pkgs.pipewire pkgs.aws-lc ];
      # winit and wgpu dlopen these at runtime instead of linking them
      runtimeLibs = with pkgs; [
        wayland
        libxkbcommon
        vulkan-loader
        libGL
        libx11
        libxcursor
        libxi
        libxrandr
      ];
      # link import and text to speech run these, and system ones win
      tools = [ pkgs.yt-dlp pkgs.ffmpeg pkgs.piper-tts ];
    in
    {
      packages.${system}.default = pkgs.rustPlatform.buildRustPackage {
        pname = "voicenote";
        version = "0.3.0";
        src = ./.;
        cargoLock.lockFile = ./Cargo.lock;
        inherit buildInputs;
        nativeBuildInputs = nativeBuildInputs ++ [ pkgs.makeWrapper ];
        dontUseCmakeConfigure = true;
        postInstall = ''
          install -Dm644 assets/io.github.sidharthify.voicenote.desktop -t $out/share/applications
          install -Dm644 assets/io.github.sidharthify.voicenote.metainfo.xml -t $out/share/metainfo
          install -Dm644 assets/voicenote.svg $out/share/icons/hicolor/scalable/apps/io.github.sidharthify.voicenote.svg
        '';
        postFixup = ''
          patchelf --add-rpath ${pkgs.lib.makeLibraryPath runtimeLibs} $out/bin/voicenote
          wrapProgram $out/bin/voicenote --suffix PATH : ${pkgs.lib.makeBinPath tools}
        '';
      };

      devShells.${system}.default = pkgs.mkShell {
        inherit buildInputs;
        nativeBuildInputs = nativeBuildInputs ++ [
          pkgs.cargo
          pkgs.rustc
          pkgs.clippy
          pkgs.rustfmt
          pkgs.rust-analyzer
        ] ++ tools;
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeLibs;
      };
    };
}
