# AI assistant

You can let an AI assistant, for example Claude, work with the open CgeoCAD window. You tell the assistant what you want in normal words: "make the box 20 mm wider and export it as STL". The assistant changes the values, and you see each change in the window.

![An assistant changes a model](https://raw.githubusercontent.com/cgeosoft/cgeocad/main/assets/tour/8-agent.jpg)

The connection uses MCP (Model Context Protocol). MCP is a standard that lets an AI program use the tools of another program. A program with an AI assistant that can use MCP is an "MCP client". Claude Desktop is one.

## What the assistant can do

- Read the model, its parameters and its source code.
- Change the values of parameters and build the model.
- Look at the model. CgeoCAD sends it a picture.
- Change the view: the tab, the camera direction, part colors, explode and section.
- Prepare the print plate in the [Optimize](Optimize) tab: the print area, the print fixes, the orientation of the parts and the splits.
- Slice the plate and read the estimate.
- Export the plate as STL and 3MF files, export STEP files, and save photos.
- Load and save parameter sets.
- Open a different `.scad` file or a project.
- In a project: list the objects, add a model, a mesh or a box, change the values of an object, move or turn it, remove it from the project, and show another scene. The changes go to the working copy of the project. You save them with **File > Save project**.
- Change the shape of an object with [sculpt steps](Sculpt), for example "give the roof a mushroom shape". The steps stay in the project and run again after each change of the parameters, without the assistant.

A message in the 3D view names each change that the assistant makes.

## What the assistant cannot do

- It cannot delete a file or a parameter set.
- It does not replace a file that exists, unless it asks for that explicitly.
- It can open only `.scad` and `.cgeocad` files, it can make only `.scad` files, and it can save photos only as `.png` files.
- It does not save the project file. A removed object comes back with **File > Discard changes…**, until you save.
- It makes a new model only in a file that does not exist.
- It cannot include a plugin. When a step needs the plugin Sculpt, you click **Include** in the window.

## Connect an assistant

The easiest way is **File > Settings** (or the gear in the left strip), on the **MCP server** page. It shows the steps and **Copy** buttons with the correct path of CgeoCAD for your computer:

1. Open **Settings** and select **MCP server** under **Connections**.
2. Select your AI tool: **Claude Desktop**, **Claude Code**, **Cursor**, **VS Code**, **Codex**, **Gemini CLI** or **Other client**.
3. Follow the numbered steps and click **Copy** next to the file path, the command or the settings text.

You can also click **Connect an agent** on the start page (or at the end of **Help > Welcome tour**), which shows the text for Claude Desktop and Claude Code, with a button to open **Settings > MCP server** for more clients.

### Claude Desktop and other clients

Add the copied text to the configuration file of the client. For Claude Desktop, the file is `claude_desktop_config.json`. Then start Claude Desktop again.

The text looks like this:

```json
{
  "mcpServers": {
    "cgeocad": {
      "command": "cgeocad",
      "args": ["mcp"]
    }
  }
}
```

### Claude Code

Run the copied command in a terminal. It looks like this:

```bash
claude mcp add cgeocad -- "cgeocad" mcp
```

### From version 0.8

CgeoCAD was CoCAD before version 0.9. The command `cocad` does not exist any more. If your client has `"command": "cocad"` or a path that ends in `cocad`, change it to `cgeocad`, and change the server name `cocad` to `cgeocad`. Then start the client again. When CgeoCAD copies the settings of version 0.8 at its first start, it shows this one time.

## Use it

1. Start CgeoCAD and open a model, or ask the assistant to make a new model. If CgeoCAD is not open, the assistant can start it when it opens or makes a model.
2. Ask the assistant in your own words. Examples:
   - "Make a new model of a phone stand in my Documents folder."
   - "Which parameters does this model have?"
   - "Set the number of teeth to 24 and show me the result."
   - "Save a photo of the part to my Pictures folder."
   - "Turn on the bed chamfer and export the plate as 3MF."

Do not minimize the CgeoCAD window. A minimized window may not answer until you restore it.

## Turn it on or off

The MCP server is on by default.

1. Open **File > Settings**.
2. Select the **MCP server** page.
3. Change **Allow MCP clients**.

The change saves itself after a moment. Other open CgeoCAD windows change at their next start.

## Is it safe?

Only programs on your own computer can connect. CgeoCAD does not listen on the network. Any program that runs with your user account can use the connection, which means that it can control the window and write export files. If you do not use an assistant, you can turn the server off.

For the data that CgeoCAD sends about assistant actions, see [Privacy](Privacy#when-an-ai-assistant-is-connected).

---

**For technical readers.** The full list of tools, the limits and the security model are in the [MCP reference](MCP-reference).
