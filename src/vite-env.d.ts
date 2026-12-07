/// <reference types="vite/client" />

interface UrbanThatBridge {
  importOsm: (bbox: import('./domain/SceneOrigin').BBox) => Promise<import('./osm/overpassClient').OverpassResponse>;
  platform: NodeJS.Platform;
  versions: {
    node: string;
    chrome: string;
    electron: string;
  };
}

declare global {
  interface Window {
    urbanthat?: UrbanThatBridge;
  }
}

export {};
