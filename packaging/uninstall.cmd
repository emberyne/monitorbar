@echo off
setlocal
set DEST=%LOCALAPPDATA%\Programs\MonitorBar
echo   正在卸载 MonitorBar...

rem 结束进程树并等待真正退出，否则 exe 句柄未释放、文件删不掉
taskkill /T /IM monitor-bar.exe /F >nul 2>&1
taskkill /T /IM MonitorBar.exe /F >nul 2>&1
call :waitexit monitor-bar.exe
call :waitexit MonitorBar.exe

del /f /q "%DEST%\monitor-bar.exe" >nul 2>&1
del /f /q "%DEST%\MonitorBar.exe" >nul 2>&1
rmdir "%DEST%" >nul 2>&1
del "%APPDATA%\Microsoft\Windows\Start Menu\Programs\MonitorBar.lnk" >nul 2>&1
del "%USERPROFILE%\Desktop\MonitorBar.lnk" >nul 2>&1
del "%USERPROFILE%\Desktop\monitor-bar.lnk" >nul 2>&1
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\MonitorBar" /f >nul 2>&1
reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v MonitorBar /f >nul 2>&1
rem 如果脚本在安装目录内运行，目录会被自身占用：交给独立临时脚本重试清理
if /I "%~dp0"=="%DEST%\" (
  >"%TEMP%\MonitorBar_cleanup.cmd" echo @echo off
  >>"%TEMP%\MonitorBar_cleanup.cmd" echo cd /d "%TEMP%"
  >>"%TEMP%\MonitorBar_cleanup.cmd" echo set /a N=0
  >>"%TEMP%\MonitorBar_cleanup.cmd" echo :retry
  >>"%TEMP%\MonitorBar_cleanup.cmd" echo rd /s /q "%DEST%" ^>nul 2^>nul
  >>"%TEMP%\MonitorBar_cleanup.cmd" echo if not exist "%DEST%" goto done
  >>"%TEMP%\MonitorBar_cleanup.cmd" echo set /a N+=1
  >>"%TEMP%\MonitorBar_cleanup.cmd" echo if %%N%% geq 30 goto done
  >>"%TEMP%\MonitorBar_cleanup.cmd" echo ping -n 2 127.0.0.1 ^>nul
  >>"%TEMP%\MonitorBar_cleanup.cmd" echo goto retry
  >>"%TEMP%\MonitorBar_cleanup.cmd" echo :done
  >>"%TEMP%\MonitorBar_cleanup.cmd" echo del "%%~f0"
  pushd "%TEMP%"
  start "" /min "MonitorBar_cleanup.cmd"
  popd
)
echo   已卸载（监控数据配置保留在 %APPDATA%\io.github.emberyne.monitorbar）
ping -n 4 127.0.0.1 >nul
endlocal
exit /b 0

:waitexit
set /a WWAIT=0
:waitloop
tasklist /FI "IMAGENAME eq %1" 2>nul | find /I "%1" >nul
if errorlevel 1 goto :eof
set /a WWAIT+=1
if %WWAIT% geq 20 goto :eof
ping -n 2 127.0.0.1 >nul
goto waitloop
