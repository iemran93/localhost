# Rust HTTP Server (Localhost)

A **high-performance**, **single-threaded**, **non-blocking** HTTP/1.1 server written from scratch in **Rust** using `epoll` for I/O multiplexing.

Supports **virtual hosting**, **CGI execution**, **file upload**, **sessions**, **custom error pages**, **route configuration**, and **connection timeouts** — all via a clean configuration file.

---

## Features

| Feature                             | Status |
| ----------------------------------- | ------ |
| HTTP/1.1 (GET, POST, DELETE)        | Yes    |
| Virtual Hosting (`Host` header)     | Yes    |
| CGI (`.py`, `.cgi`, etc.)           | Yes    |
| Chunked & unchunked encoding        | Yes    |
| File upload & download              | Yes    |
| Server-side sessions & cookies      | Yes    |
| Custom error pages (400, 404, etc.) | Yes    |
| Client body size limit              | Yes    |
| Connection timeout                  | Yes    |
| Directory listing (`autoindex`)     | Yes    |
| Route-specific HTTP methods         | Yes    |
| Single `epoll_wait` per loop        | Yes    |
| No external HTTP/crate dependencies | Yes    |

---

## Usage

1. Clone the repository:
   ```bash
   git clone https://learn.reboot01.com/git/emarei/localhost.git
   ```
2. Navigate to the project directory:
   ```bash
   cd localhost
   ```
3. Rune the server:
   ```bash
   cargo run
   ```
4. View the Demo page:
   Open your web browser and navigate to `http://localhost:8080`.

The Demo page demonstrates various features of the server, including file upload, CGI execution, and session handling.
