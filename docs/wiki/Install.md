# Install

CgeoCAD needs two programs on your computer:

1. **OpenSCAD**, a development snapshot. This program calculates the shape of the model. CgeoCAD uses it in the background. You do not need to open it.
2. **CgeoCAD.** This is the app with the window that you use.

## Step 1: install an OpenSCAD development snapshot

CgeoCAD builds the models with the **Manifold** backend of OpenSCAD. The development snapshots (nightly builds) of OpenSCAD have it. The release 2021.01 does not. The `openscad` package of Debian 13 is the release 2021.01, so it does not work with CgeoCAD.

The download page is <https://openscad.org/downloads.html#snapshots>.

### Linux, without a terminal

1. Open the OpenSCAD download page. In **Development Snapshots**, download the AppImage file for Linux.
2. Allow the file to run as a program. Your file manager has this permission in the properties of the file.
3. Install CgeoCAD and start it (see below). The notice **CgeoCAD did not find OpenSCAD** shows. Click **Select the program…** and select the file.

When the notice then shows **The file does not run as a program**, give the file the permission again, or use the package below.

### Debian and Ubuntu, with a terminal

1. Add the OpenSCAD repository on `download.opensuse.org` (`home:/t-paul`) to the package sources. On Debian 13, the source line is:

   ```
   deb https://download.opensuse.org/repositories/home:/t-paul/Debian_13/ ./
   ```

   Other releases use another folder name.
2. Add the signing key of the repository, as the OpenSCAD download page shows.
3. Install the package `openscad-nightly`:

   ```bash
   sudo apt update && sudo apt install openscad-nightly
   ```

### Windows

1. Download a development snapshot for Windows from the OpenSCAD download page.
2. Install it. CgeoCAD looks in `C:\Program Files\OpenSCAD (Nightly)` and `C:\Program Files\OpenSCAD`.

### macOS

1. Download a development snapshot for macOS from the OpenSCAD download page.
2. Install it in the **Applications** folder.

## Step 2: install CgeoCAD

Download the file for your system from the [releases page](https://github.com/cgeosoft/cgeocad/releases).

| System | File | How to install |
|---|---|---|
| Debian, Ubuntu | `cgeocad_<version>_amd64.deb` | Run `sudo apt install ./cgeocad_<version>_amd64.deb` in a terminal. The package does not install OpenSCAD. |
| Other Linux | `cgeocad-<version>-linux-x86_64.tar.gz` | Unpack the file and run `cgeocad`. The system must have GTK 3 and a Vulkan driver (for example `mesa-vulkan-drivers`). |
| Windows | `cgeocad-<version>-windows-x86_64.zip` | Unpack the file and run `cgeocad.exe`. |
| macOS (Apple Silicon and Intel) | `cgeocad-<version>-macos-universal.zip` | Unpack the file and move **CgeoCAD** to Applications. |

CgeoCAD needs a graphics driver with Vulkan (Linux and Windows), Metal (macOS) or DirectX 12 (Windows). Without one, CgeoCAD shows a message and stops. On Debian and Ubuntu, the package `mesa-vulkan-drivers` has the Vulkan drivers.

**macOS:** the app is not signed. The first time, right-click the app and choose **Open**.

## Step 3: start CgeoCAD

Start CgeoCAD. At the first start, CgeoCAD asks about your [privacy choices](Privacy) and shows a welcome tour.

Look at the bottom of the window. Point to **Ready** or **No file** at the right of the status bar. The popup shows the OpenSCAD version when CgeoCAD found OpenSCAD.

## If CgeoCAD does not find OpenSCAD with Manifold

When CgeoCAD finds no OpenSCAD with the Manifold backend, it shows a notice at the start. CgeoCAD does not build a model until it finds a development snapshot. The title of the notice tells the problem:

| Title | Problem |
|---|---|
| **CgeoCAD did not find OpenSCAD** | No OpenSCAD program is at the usual places |
| **CgeoCAD cannot run OpenSCAD** | The file of the settings is there, but it does not run as a program |
| **CgeoCAD needs OpenSCAD with Manifold** | The program is a release without the Manifold backend, for example 2021.01 |

The status bar shows the same problem: "Not built: OpenSCAD not found", "Not built: OpenSCAD does not run" or "Not built: OpenSCAD has no Manifold".

The notice shows:

- **Found**: the OpenSCAD version that CgeoCAD found, **Not found**, or **The file does not run as a program**.
- **Binary**: the program that CgeoCAD tried.
- The ways to get a snapshot for your system, the same as in step 1. On Linux, the first way needs no terminal. Click **Copy** to copy a command.
- A link to the development snapshots on the OpenSCAD download page.

The buttons of the notice:

- **Check again**: use it after you install a snapshot.
- **Select the program…**: select the OpenSCAD program, or its AppImage file, in a file window. CgeoCAD saves it as the **Binary** of the settings and checks it at once.
- **OpenSCAD settings**: open the **OpenSCAD** page of the settings, for the binary and its arguments.

When the variable `OPENSCAD` of your system is set, it wins over the program of the settings. The notice then tells it, and **Select the program…** is off.

## Updates

CgeoCAD does not install updates. When a newer version exists, a small notice shows at the bottom right of the window. Click the notice to see the changes and to open the download page. See [Settings](Settings#updates).

## Next step

Go to [First steps](First-steps).

---

**For technical readers.** CgeoCAD looks for `openscad-nightly`, then `openscad`, on the `PATH`, then in `C:\Program Files\OpenSCAD (Nightly)`, `C:\Program Files\OpenSCAD`, `/Applications/OpenSCAD (Nightly).app`, `/Applications/OpenSCAD.app` and Homebrew. It uses the first program that has the Manifold backend. See [OpenSCAD engine and files](OpenSCAD-engine-and-files). To build the app yourself, see [Build from source](Build-from-source).
