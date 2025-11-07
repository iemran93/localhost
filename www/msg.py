import sys
print("Content-Type: text/html\n")
body = sys.stdin.read()
print("Hello from Python! Body received: " + body)
