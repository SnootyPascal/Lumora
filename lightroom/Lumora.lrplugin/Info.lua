-- Lumora for Lightroom Classic. Installed and updated by the Lumora app.
return {
  LrSdkVersion = 12.0,
  LrSdkMinimumVersion = 10.0,
  LrToolkitIdentifier = 'studio.lumora.photo',
  LrPluginName = 'Lumora',
  LrPluginInfoUrl = 'https://github.com/joemalott/retoucan',
  LrInitPlugin = 'Init.lua',
  -- Start the bridge when Lightroom launches, not on first menu use;
  -- Lumora needs the heartbeat to know Lightroom is open.
  LrForceInitPlugin = true,
  LrShutdownPlugin = 'Shutdown.lua',
  LrLibraryMenuItems = {
    { title = 'Edit Selected Photos with Lumora', file = 'EditSelected.lua', enabledWhen = 'photosSelected' },
    { title = 'Apply Waiting Lumora Edits Now', file = 'ApplyNow.lua' },
  },
  LrExportMenuItems = {
    { title = 'Edit Selected Photos with Lumora', file = 'EditSelected.lua', enabledWhen = 'photosSelected' },
  },
  VERSION = { major = 0, minor = 1, revision = 0 },
}
