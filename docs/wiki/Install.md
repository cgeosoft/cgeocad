# Install

CgeoCAD needs two programs on your computer:

1. **OpenSCAD**, a development snapshot. This program calculates the shape of the model. CgeoCAD uses it in the background. You do not need to open it.
2. **CgeoCAD.** This is the app with the window that you use.

## Step 1: install an OpenSCAD development snapshot

CgeoCAD builds the models with the **Manifold** backend of OpenSCAD. The development snapshots (nightly builds) of OpenSCAD have it. The release 2021.01 does not. The `openscad` package of Debian 13 is the release 2021.01, so it does not work with CgeoCAD.

The download page is <https://openscad.org/downloads.html#snapshots>.

### Debian and Ubuntu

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

When CgeoCAD finds no OpenSCAD with the Manifold backend, it shows the notice **CgeoCAD needs OpenSCAD with Manifold** at the start. CgeoCAD does not build a model until it finds a development snapshot. The notice shows:

- **Found**: the OpenSCAD version that CgeoCAD found, or "not found".
- **Binary**: the program that CgeoCAD tried.
- **Steps**: the install steps for your system, the same as in step 1. Click **Copy** to copy a command.
- A link to the development snapshots on the OpenSCAD download page.

After you install a snapshot, click **Check again**.

If you installed the snapshot in a different folder:

1. Click **OpenSCAD settings** in the notice, or open **File > Settings** and select the **OpenSCAD** page.
2. Click **Browse** and select the OpenSCAD program.
3. Click **Save**.

## Updates

CgeoCAD does not install updates. When a newer version exists, a small notice shows at the bottom right of the window. Click the notice to see the changes and to open the download page. See [Settings](Settings#updates).

## Next step

Go to [First steps](First-steps).

---

**For technical readers.** CgeoCAD looks for `openscad-nightly`, then `openscad`, on the `PATH`, then in `C:\Program Files\OpenSCAD (Nightly)`, `C:\Program Files\OpenSCAD`, `/Applications/OpenSCAD (Nightly).app`, `/Applications/OpenSCAD.app` and Homebrew. It uses the first program that has the Manifold backend. See [OpenSCAD engine and files](OpenSCAD-engine-and-files). To build the app yourself, see [Build from source](Build-from-source).
