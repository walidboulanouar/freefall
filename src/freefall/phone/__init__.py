"""Phone client on the local network: pair, enroll a voice, listen and talk."""

from .server import PhoneServer, phone_status_path, start_phone

__all__ = ["PhoneServer", "phone_status_path", "start_phone"]
