# Build DigiThrone

The initial source baseline uses Throne's build system. On Windows the
application is built as `DigiThrone.exe`, the Go core is packaged as
`DigiThroneCore.exe`, and the Inno Setup definition in
`script/windows_installer.iss` produces `DigiThrone-Setup-x64.exe`.
Use a disposable VM for installation and runtime tests.

## Check out the source

```bash
git clone https://github.com/Digitalvps-Ir/Digithrone.git
cd Digithrone
cmake -DROOT="$PWD" -P cmake/EngineBoundary.cmake
```

The last command checks the separation between the C++ engine and UI. CMake
3.20 or newer can run this check without Qt or the Go dependencies.

## Build Windows test packages

For an x64 preview, use **DigiThrone Windows x64 preview** in GitHub Actions.
It compiles `DigiThrone.exe`, builds `DigiThroneCore.exe` from `core/`, packages
the portable ZIP, builds `DigiThrone-Setup-x64.exe` with Inno Setup, and
silently installs and launches the installer once in CI. Download the ZIP,
installer and SHA-256 file from the rolling release. Both preview and stable
Windows packages are currently unsigned, so verify their SHA-256 checksums
before installation. The preview uses a desktop build without compiler
optimizations. Use a disposable Windows VM to try connection modes and routing.

A semantic version tag on `main` publishes the tested installer, portable
archive, and `SHA256SUMS` as a stable GitHub Release only after the Windows
launch, install, and isolated TUN checks pass. A manual run on `main` updates
the rolling `preview-windows-x64` pre-release after the same checks. A failed
check leaves the previous release untouched.

The imported [Throne build matrix](../.github/workflows/build.yml) is the
reference for assembling the application, Go core, dashboard, assets, and
installer. In GitHub Actions, manually run **Throne build matrix** on the
branch under test with tag `1.4.6` for the initial baseline. Enable **tests**
when the run should include upstream smoke and end-to-end jobs. Use the
packages from the run's artifacts for the [Windows test plan](WINDOWS-VALIDATION.md).

| Stage | Windows baseline |
| --- | --- |
| Go core | Go 1.27.4 and protoc 36.2 in the build matrix. See [build_go.sh](../script/build_go.sh). |
| Win64 desktop | Visual Studio 2022, Ninja, Qt 6.12.1, and OpenSSL. See the Windows steps in the build matrix. |
| Windows ARM64 | Native ARM64 runner with the matching MSVC, Qt and OpenSSL toolchain. |
| Deployment | [deploy_windows.sh](../script/deploy_windows.sh) assembles the executable and core. [pack_release.sh](../script/pack_release.sh) and the [Inno Setup definition](../script/windows_installer.iss) handle packaging. |

For a local toolchain, follow the matching matrix job for fetching the Qt
and OpenSSL builds, preparing `srslist.h` in the build directory, building the
Go core, and assembling the dependencies. Building the CMake target alone
produces the desktop executable. The deployment and packing steps produce the
runtime bundle used for testing.
