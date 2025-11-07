import os

print("Content-Type: text/plain\r\n")

for key, value in sorted(os.environ.items()):
    if key.startswith("HTTP_") or key in ["REQUEST_METHOD", "PATH_INFO", "CONTENT_LENGTH"]:
        print(f"{key} = {value}")
