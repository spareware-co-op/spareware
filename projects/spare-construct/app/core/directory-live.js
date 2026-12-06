// The directory's live notices (the server's /ws/directory, server/src/directory_live.rs): the
// server says only that the directory changed, and the page reads again what it may see
// (core/hub.js, directoryChanged). Notices that come while a read is under way make one more read
// after it, however many came. A closed socket opens again after a second.

/** Listens for the directory's notices, running `changed` after each, one at a time. */
function listen(changed) {
  let reading = false;
  let again = false;
  const read = async () => {
    if (reading) {
      again = true;
      return;
    }
    reading = true;
    try {
      do {
        again = false;
        await changed();
      } while (again);
    } catch {
      // A read that failed is tried at the next notice; the page keeps what it showed.
    } finally {
      reading = false;
    }
  };
  const open = () => {
    const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
    const socket = new WebSocket(`${scheme}://${location.host}/ws/directory`);
    socket.onmessage = (event) => {
      if (JSON.parse(event.data).t === 'directory') read();
    };
    socket.onclose = () => setTimeout(open, 1000);
  };
  open();
}

export { listen };
