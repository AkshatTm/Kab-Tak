import os
import socket
import sys
import threading

import uvicorn

from app.main import create_app
from app.settings import Settings


class Server(uvicorn.Server):
    async def startup(self, sockets: list[socket.socket] | None = None) -> None:
        await super().startup(sockets=sockets)
        assert sockets
        print(f"KABTAK_READY port={sockets[0].getsockname()[1]}", flush=True)


def watch_parent(server: Server) -> None:
    fd = os.dup(0)
    null = os.open(os.devnull, os.O_RDONLY)
    os.dup2(null, 0)
    os.close(null)

    def wait() -> None:
        try:
            os.read(fd, 1)
        except OSError:
            pass
        server.should_exit = True

    threading.Thread(target=wait, daemon=True).start()


def main() -> None:
    settings = Settings()
    if not settings.token:
        sys.exit("KABTAK_TOKEN is not set")
    config = uvicorn.Config(
        create_app(settings), log_level="warning", access_log=False, timeout_graceful_shutdown=2
    )
    server = Server(config)
    sock = socket.socket()
    sock.bind(("127.0.0.1", 0))
    watch_parent(server)
    server.run(sockets=[sock])


if __name__ == "__main__":
    main()
