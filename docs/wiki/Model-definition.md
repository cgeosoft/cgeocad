# Model definition

*Advanced topic. This page is for persons who write OpenSCAD models.*

The data of a model is in its project file: one entry in the block `models` of the `.cgeocad` file. The entry holds the title, the description, the part names and colors, the [parameter sets](Parameter-sets), the [units](Units), the plugins and the plugin settings of the model. See [Project file](Project-file#models).

A `.scad` file that you open alone is in an unsaved project. **File > Save project** writes it as a `.cgeocad` file. See [Projects](Projects).

Version 0.9 kept this data in a model definition file `<model>.yml` next to the `.scad` file. Later versions do not read it. [Model data of version 0.9](Project-file#model-data-of-version-09) tells how to copy its keys into the project file.
