importScripts('live-formats.js');

self.onmessage = ({ data }) => {
  try { self.postMessage({ result: liveFormats.playlist(data.text, data.base) }); }
  catch (error) { self.postMessage({ error: error.message }); }
};
