// self_run_all.h's run_self_env on Windows: one case's process started with its own environment block (its "NAME=value"
// set, its "NAME" taken out), the others' cases running beside it in the same process, so no variable of this process is
// changed. Its stdout read through a pipe of its own (stderr too, or left as this process's), "\r\n" read as "\n" as
// _popen's text mode reads it; its exit status the case's. Its own file, in the doctest libraries: windows.h stays out of
// the checks.
#ifdef _WIN32
#include <windows.h>

#include <algorithm>
#include <cstring>
#include <string>
#include <vector>

static std::string env_name(const std::string& e) {
  const size_t eq = e.find('=', 1);   // (from 1: Windows' own "=C:=C:\..." entries)
  return e.substr(0, eq);
}

static bool same_name(const std::string& a, const std::string& b) { return _stricmp(a.c_str(), b.c_str()) == 0; }

static std::string env_block(const std::vector<std::string>& env) {
  std::vector<std::string> vars;
  if (char* block = GetEnvironmentStringsA()) {
    for (const char* p = block; *p; p += std::strlen(p) + 1) {
      const std::string e = p;
      const bool named = std::any_of(env.begin(), env.end(), [&](const std::string& c) { return same_name(env_name(c), env_name(e)); });
      if (!named) vars.push_back(e);
    }
    FreeEnvironmentStringsA(block);
  }
  for (const auto& c : env)
    if (c.find('=') != std::string::npos) vars.push_back(c);
  std::sort(vars.begin(), vars.end(), [](const std::string& a, const std::string& b) {   // (sorted by name, as Windows keeps it)
    return _stricmp(env_name(a).c_str(), env_name(b).c_str()) < 0;
  });
  std::string out;
  for (const auto& v : vars) out += v + '\0';
  return out + '\0';
}

int ls_run_env(const std::string& cmd, const std::vector<std::string>& env, bool stderr_too, std::string& out) {
  SECURITY_ATTRIBUTES sa{sizeof sa, nullptr, TRUE};
  HANDLE rd = nullptr, wr = nullptr;
  if (!CreatePipe(&rd, &wr, &sa, 0)) return -1;
  SetHandleInformation(rd, HANDLE_FLAG_INHERIT, 0);
  HANDLE err = wr;
  if (!stderr_too && !DuplicateHandle(GetCurrentProcess(), GetStdHandle(STD_ERROR_HANDLE), GetCurrentProcess(), &err, 0, TRUE,
                                      DUPLICATE_SAME_ACCESS))
    err = nullptr;
  // (the child inherits only its own handles: the cases are started from several threads at once, and a pipe's write
  // end inherited by another case's process would hold that pipe open until that process ends)
  HANDLE handles[2] = {wr, err};
  const DWORD count = err && err != wr ? 2 : 1;
  SIZE_T size = 0;
  InitializeProcThreadAttributeList(nullptr, 1, 0, &size);
  std::vector<char> attrs(size);
  auto* list = reinterpret_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(attrs.data());
  InitializeProcThreadAttributeList(list, 1, 0, &size);
  UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, handles, count * sizeof(HANDLE), nullptr, nullptr);
  STARTUPINFOEXA si{};
  si.StartupInfo.cb = sizeof si;
  si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
  si.StartupInfo.hStdOutput = wr;
  si.StartupInfo.hStdError = err;
  si.lpAttributeList = list;
  std::string line = cmd, block = env_block(env);
  PROCESS_INFORMATION pi{};
  const BOOL made = CreateProcessA(nullptr, line.data(), nullptr, nullptr, TRUE, EXTENDED_STARTUPINFO_PRESENT, block.data(),
                                   nullptr, &si.StartupInfo, &pi);
  DeleteProcThreadAttributeList(list);
  CloseHandle(wr);
  if (err && err != wr) CloseHandle(err);
  if (!made) {
    CloseHandle(rd);
    return -1;
  }
  CloseHandle(pi.hThread);
  char buf[4096];
  DWORD n;
  while (ReadFile(rd, buf, sizeof buf, &n, nullptr) && n) out.append(buf, n);
  CloseHandle(rd);
  WaitForSingleObject(pi.hProcess, INFINITE);
  DWORD code = (DWORD)-1;
  GetExitCodeProcess(pi.hProcess, &code);
  CloseHandle(pi.hProcess);
  std::string text;   // ("\r\n" as "\n", as _popen's "r" reads it)
  for (size_t i = 0; i < out.size(); i++)
    if (!(out[i] == '\r' && i + 1 < out.size() && out[i + 1] == '\n')) text += out[i];
  out = text;
  return (int)code;
}
#endif
