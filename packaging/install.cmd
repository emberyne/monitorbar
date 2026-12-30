@echo off
setlocal
set DEST=%LOCALAPPDATA%\Programs\MonitorBar
set EXE=MonitorBar.exe

if not exist "%~dp0%EXE%" (
  echo.
  echo   安装包不完整：缺少 %EXE%
  echo   请重新解压完整的安装包后重试。
  pause
  exit /b 1
)
echo.
echo   MonitorBar 安装程序
echo   -------------------
if not exist "%DEST%" mkdir "%DEST%"
if not exist "%DEST%" (
  echo   安装失败：无法创建目录 %DEST%
  pause
  exit /b 1
)
rem 兼容旧版：结束旧进程（含历史文件名）并等待真正退出后再覆盖
taskkill /T /IM monitor-bar.exe /F >nul 2>&1
taskkill /T /IM %EXE% /F >nul 2>&1
call :waitexit monitor-bar.exe
call :waitexit %EXE%
copy /Y "%~dp0%EXE%" "%DEST%\" >nul
if errorlevel 1 (
  echo   安装失败：无法写入 %DEST%\%EXE%
  echo   请先退出 MonitorBar 后重试，或检查目录权限。
  pause
  exit /b 1
)
del /f /q "%DEST%\monitor-bar.exe" >nul 2>&1
copy /Y "%~dp0uninstall.cmd" "%DEST%\" >nul
if errorlevel 1 (
  echo   安装失败：无法写入卸载程序。
  pause
  exit /b 1
)
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$s = New-Object -ComObject WScript.Shell;" ^
  "$lnk = $s.CreateShortcut([Environment]::GetFolderPath('Programs') + '\MonitorBar.lnk');" ^
  "$lnk.TargetPath = $env:LOCALAPPDATA + '\Programs\MonitorBar\MonitorBar.exe';" ^
  "$lnk.WorkingDirectory = $env:LOCALAPPDATA + '\Programs\MonitorBar';" ^
  "$lnk.Description = 'MonitorBar 系统监控条';" ^
  "$lnk.Save();" ^
  "$d = $s.CreateShortcut([Environment]::GetFolderPath('Desktop') + '\MonitorBar.lnk');" ^
  "$d.TargetPath = $env:LOCALAPPDATA + '\Programs\MonitorBar\MonitorBar.exe';" ^
  "$d.WorkingDirectory = $env:LOCALAPPDATA + '\Programs\MonitorBar';" ^
  "$d.Description = 'MonitorBar 系统监控条';" ^
  "$d.Save()"
for /f "usebackq delims=" %%v in (`powershell -NoProfile -Command "(Get-Item '%DEST%\%EXE%').VersionInfo.ProductVersion"`) do set "VER=%%v"
if not defined VER set VER=1.0.0
set "UNKEY=HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\MonitorBar"
reg add "%UNKEY%" /v DisplayName /t REG_SZ /d "MonitorBar" /f >nul
reg add "%UNKEY%" /v DisplayVersion /t REG_SZ /d "%VER%" /f >nul
reg add "%UNKEY%" /v Publisher /t REG_SZ /d "MonitorBar Contributors" /f >nul
reg add "%UNKEY%" /v InstallLocation /t REG_SZ /d "%DEST%" /f >nul
reg add "%UNKEY%" /v DisplayIcon /t REG_SZ /d "%DEST%\%EXE%,0" /f >nul
reg add "%UNKEY%" /v UninstallString /t REG_SZ /d "\"%DEST%\uninstall.cmd\"" /f >nul
reg add "%UNKEY%" /v NoModify /t REG_DWORD /d 1 /f >nul
reg add "%UNKEY%" /v NoRepair /t REG_DWORD /d 1 /f >nul
rem migrate an existing "start with Windows" entry to the installed copy
reg query "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v MonitorBar >nul 2>&1
if not errorlevel 1 reg add "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v MonitorBar /t REG_SZ /d "\"%DEST%\%EXE%\"" /f >nul
echo   已安装到: %DEST%  (v%VER%)
echo   已创建开始菜单和桌面快捷方式
pushd "%DEST%"
start "" "%EXE%"
popd
echo   程序已启动。此窗口 3 秒后自动关闭。
ping -n 4 127.0.0.1 >nul
endlocal
exit /b 0

:waitexit
rem %1 = image name; wait until it is gone (max ~10s)
set /a WWAIT=0
:waitloop
tasklist /FI "IMAGENAME eq %1" 2>nul | find /I "%1" >nul
if errorlevel 1 goto :eof
set /a WWAIT+=1
if %WWAIT% geq 20 goto :eof
ping -n 2 127.0.0.1 >nul
goto waitloop
