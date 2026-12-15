`empty.aslx` is `return 0;` compiled to an image of the current format (version 2), filename `empty.asl`, with the
standard library and debug information. It is a source-cache hit in a fresh process: the image runs without the source
compiler or the library's sources being loaded. Made again (`aslc empty.asl -o empty.aslx`) whenever the format's
version changes.
