/**
 * Preload script — bridge between renderer and main process.
 * Keep surface minimal; expose only what is required.
 */
import { contextBridge, ipcRenderer } from 'electron';

contextBridge.exposeInMainWorld('urbanthat', {
  importOsm: (bbox: unknown) => ipcRenderer.invoke('osm:import', bbox),
  platform: process.platform,
  versions: {
    node: process.versions.node,
    chrome: process.versions.chrome,
    electron: process.versions.electron,
  },
});
