cmake_minimum_required(VERSION 3.16)
project(hello_win32 C)
add_executable(hello-win32 main.c)
target_link_libraries(hello-win32 kernel32 user32)
