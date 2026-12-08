# The gate of ci.yml, minus iOS and the WIT check, which needs the target branch's wit/.
{
  pkgs,
  crane,
  fenix,
}:

let
  inherit (pkgs) lib;
  android = import ./android.nix { inherit pkgs; };
  sunhook = import ./sunhook.nix { inherit lib; };
  inherit ((lib.importTOML ../Cargo.toml).workspace.package) version;

  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../.cargo
      ../Cargo.toml
      ../Cargo.lock
      ../crates
      ../wit
    ];
  };

  nightlyToolchain =
    with fenix;
    combine [
      latest.cargo
      latest.clippy
      latest.rustc
      latest.rust-src
      targets.aarch64-linux-android.latest.rust-std
      targets.armv7-linux-androideabi.latest.rust-std
    ];
  stableToolchain =
    with fenix;
    combine [
      stable.cargo
      stable.clippy
      stable.rustc
      targets.x86_64-pc-windows-msvc.stable.rust-std
    ];
  craneNightly = (crane.mkLib pkgs).overrideToolchain nightlyToolchain;
  craneStable = (crane.mkLib pkgs).overrideToolchain stableToolchain;

  cargoVendorDir = craneNightly.vendorCargoDeps {
    inherit src;
    overrideVendorGitCheckout =
      _: drv:
      drv.overrideAttrs {
        postPatch = ''
          substituteInPlace rust/sunhook-sys/build.rs \
            --replace-fail '"../../shadowhook/src/main/cpp"' '"${sunhook}/shadowhook/src/main/cpp"'
        '';
      };
  };

  common = {
    inherit src version cargoVendorDir;
    pname = "sunbird";
    strictDeps = true;
    CARGO_PROFILE = "dev";
    nativeBuildInputs = [
      pkgs.llvmPackages.clang
      pkgs.rustPlatform.bindgenHook
    ];
  };

  # bindgen asks `clang` for its include paths, and Nix's wrapped clang answers with the host's
  # glibc, so cross builds point it at an unwrapped clang.
  crossBindgen = clang: {
    LIBCLANG_PATH = "${lib.getLib pkgs.llvmPackages.libclang}/lib";
    CLANG_PATH = clang;
  };

  ndkBin = "${android.ndkRoot}/toolchains/llvm/prebuilt/linux-x86_64/bin";
  ndkSysroot = "${android.ndkRoot}/toolchains/llvm/prebuilt/linux-x86_64/sysroot";
  # What `cargo ndk -t <abi> -P 28` exports, without its link step, which clippy never reaches.
  ndk =
    target: clangTarget:
    let
      env = builtins.replaceStrings [ "-" ] [ "_" ] target;
      cc = "${ndkBin}/${clangTarget}28-clang";
    in
    crossBindgen "${ndkBin}/clang"
    // {
      nativeBuildInputs = [ ];
      cargoExtraArgs = "--locked --workspace --exclude sigscan --target ${target}";
      "CC_${env}" = cc;
      "CXX_${env}" = "${cc}++";
      "AR_${env}" = "${ndkBin}/llvm-ar";
      "CARGO_TARGET_${lib.toUpper env}_LINKER" = cc;
      "BINDGEN_EXTRA_CLANG_ARGS_${env}" = "--target=${clangTarget}28 --sysroot=${ndkSysroot}";
    };

  # Microsoft's CRT and Windows SDK, as cargo-xwin downloads them.
  msvc = pkgs.stdenvNoCC.mkDerivation {
    name = "msvc-crt-sdk";
    nativeBuildInputs = [
      pkgs.xwin
      pkgs.cacert
    ];
    dontUnpack = true;
    buildPhase = ''
      xwin --accept-license --cache-dir "$TMPDIR/xwin" --arch x86_64 \
        --manifest-version 17 --sdk-version 10.0.26100 --crt-version 14.44.17.14 \
        splat --output "$TMPDIR/splat"
      cp -a "$TMPDIR/splat" "$out"
    '';
    dontInstall = true;
    outputHashMode = "recursive";
    outputHash = "sha256-4ZY5Fxo3LG44GIVPMKyEPg1UR1QDVrZXdq+TQgOrbe0=";
    meta.license = lib.licenses.unfree;
  };
  msvcIncludes = map (dir: "${msvc}/${dir}") [
    "crt/include"
    "sdk/include/ucrt"
    "sdk/include/um"
    "sdk/include/shared"
  ];
  windows =
    rustflags:
    crossBindgen "${pkgs.llvmPackages.clang-unwrapped}/bin/clang"
    // {
      nativeBuildInputs = [
        pkgs.llvmPackages.clang-unwrapped
        pkgs.llvmPackages.bintools-unwrapped
      ];
      cargoExtraArgs =
        "--locked "
        + lib.concatMapStringsSep " " (crate: "-p ${crate}") [
          "phoenix-hook"
          "phoenix-sigs"
          "phoenix-runtime"
          "phoenix-runtime-desktop"
          "phoenix-ui-desktop"
          "phoenix-loader"
          "phoenix-inject"
          "phoenix-wire"
          "phoenix-ui-mobile"
          "phoenix-themes"
        ];
      CARGO_BUILD_TARGET = "x86_64-pc-windows-msvc";
      CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = "lld-link";
      CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = toString (
        rustflags
        ++ map (dir: "-Lnative=${msvc}/${dir}") [
          "crt/lib/x86_64"
          "sdk/lib/um/x86_64"
          "sdk/lib/ucrt/x86_64"
        ]
      );
      CC_x86_64_pc_windows_msvc = "clang-cl";
      CXX_x86_64_pc_windows_msvc = "clang-cl";
      AR_x86_64_pc_windows_msvc = "llvm-lib";
      CFLAGS_x86_64_pc_windows_msvc = toString (
        [ "-Wno-unused-command-line-argument" ] ++ map (dir: "/imsvc${dir}") msvcIncludes
      );
      CXXFLAGS_x86_64_pc_windows_msvc = toString (map (dir: "/imsvc${dir}") msvcIncludes);
      BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_msvc = toString (
        [
          "--target=x86_64-pc-windows-msvc"
          "-fms-compatibility"
        ]
        ++ map (dir: "-isystem${dir}") msvcIncludes
      );
    };
  crtStatic = [
    "-C"
    "target-feature=+crt-static"
  ];

  hostDeps = craneNightly.buildDepsOnly (common // { cargoExtraArgs = "--locked --workspace"; });
  androidChecks =
    lib.mapAttrs'
      (
        abi:
        { target, clangTarget }:
        let
          args = common // ndk target clangTarget;
        in
        lib.nameValuePair "clippy-${abi}" (
          craneNightly.cargoClippy (
            args
            // {
              cargoArtifacts = craneNightly.buildDepsOnly (args // { doCheck = false; });
              cargoClippyExtraArgs = "-- -D warnings";
            }
          )
        )
      )
      {
        arm64 = {
          target = "aarch64-linux-android";
          clangTarget = "aarch64-linux-android";
        };
        armv7 = {
          target = "armv7-linux-androideabi";
          clangTarget = "armv7a-linux-androideabi";
        };
      };

  windowsTest =
    common
    // windows crtStatic
    // {
      CARGO_PROFILE = "dev-fast";
      CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER = "wine";
    };
  windowsTestDeps = craneStable.buildDepsOnly (windowsTest // { doCheck = false; });
  windowsClippy = common // windows [ ];

  sigscanArgs = common // {
    CARGO_PROFILE = "dev-fast";
    cargoExtraArgs = "--locked -p sigscan";
    doCheck = false;
  };
  sigscan = craneNightly.buildPackage (
    sigscanArgs // { cargoArtifacts = craneNightly.buildDepsOnly sigscanArgs; }
  );
  pins = lib.importJSON ../web/discord.json;
  package =
    name: pin:
    pkgs.fetchurl {
      name = "discord-${name}-${pin.version}.distro";
      inherit (pin) url sha256;
    };

  # Every locator against the two Discord builds a release is tested with on each desktop
  # platform, the pin and its `previous`.
  desktopLocators = lib.mapAttrs' (
    platform: pin:
    lib.nameValuePair "locators-${platform}" (
      pkgs.runCommand "sunbird-locators-${platform}"
        {
          src = lib.fileset.toSource {
            root = ../.;
            fileset = lib.fileset.unions [
              ../scripts/check-discord.sh
              ../web/discord.json
            ];
          };
          nativeBuildInputs = [
            pkgs.brotli
            pkgs.jq
            pkgs.python3
          ];
        }
        ''
          mkdir distro
          ${lib.concatMapStrings (pin: ''
            ln -s ${package platform pin} distro/${pin.sha256}.distro
          '') ([ pin ] ++ lib.optional (pin ? previous) pin.previous)}
          sh "$src/scripts/check-discord.sh" ${platform} ${lib.getExe' sigscan "sigscan"} distro
          touch "$out"
        ''
    )
  ) pins.distros;

  androidLocators =
    lib.mapAttrs'
      (
        abi: dir:
        let
          split = "config.${abi}";
        in
        lib.nameValuePair "locators-android-${abi}" (
          pkgs.runCommand "sunbird-locators-android-${abi}"
            {
              apk = pkgs.fetchurl {
                name = "discord-${toString pins.android.versionCode}-${split}.apk";
                url = "${pins.android.url}${split}";
                inherit (pins.android.splits.${split}) sha256;
              };
              nativeBuildInputs = [ pkgs.unzip ];
            }
            ''
              unzip -p "$apk" lib/${dir}/libapp.so > host.so || true
              [ -s host.so ] || unzip -p "$apk" lib/${dir}/liblibdiscord_wasm_host.so > host.so
              ${lib.getExe' sigscan "sigscan"} host.so check
              touch "$out"
            ''
        )
      )
      {
        arm64_v8a = "arm64-v8a";
        armeabi_v7a = "armeabi-v7a";
      };
in
androidChecks
// desktopLocators
// androidLocators
// {
  clippy-host = craneNightly.cargoClippy (
    common
    // {
      cargoArtifacts = hostDeps;
      cargoExtraArgs = "--locked --workspace";
      cargoClippyExtraArgs = "--all-targets -- -D warnings";
    }
  );

  test = craneNightly.cargoTest (
    common
    // {
      cargoArtifacts = hostDeps;
      cargoExtraArgs = "--locked --workspace";
    }
  );

  plugins-tsc =
    pkgs.runCommand "sunbird-plugins-tsc"
      {
        src = lib.fileset.toSource {
          root = ../.;
          fileset = lib.fileset.unions [
            ../plugins
            ../crates/runtime/phoenix.d.ts
          ];
        };
        nativeBuildInputs = [ pkgs.typescript ];
      }
      ''
        tsc -p "$src/plugins/tsconfig.json"
        touch "$out"
      '';

  windows-clippy = craneStable.cargoClippy (
    windowsClippy
    // {
      cargoArtifacts = craneStable.buildDepsOnly (windowsClippy // { doCheck = false; });
      cargoClippyExtraArgs = "--all-targets -- -D warnings";
    }
  );

  windows-test = craneStable.cargoTest (
    windowsTest
    // {
      cargoArtifacts = windowsTestDeps;
      nativeBuildInputs = windowsTest.nativeBuildInputs ++ [ pkgs.wineWow64Packages.stable ];
      preBuild = ''
        export HOME="$TMPDIR" WINEPREFIX="$TMPDIR/wine" WINEDEBUG=-all
      '';
    }
  );

  windows-build = craneStable.buildPackage (
    windowsTest
    // {
      cargoArtifacts = windowsTestDeps;
      cargoExtraArgs = "--locked -p phoenix-loader -p phoenix-inject";
      doCheck = false;
    }
  );
}
