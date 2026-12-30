Option Explicit
Dim shell, folder, command, status
Set shell = CreateObject("WScript.Shell")
folder = CreateObject("Scripting.FileSystemObject").GetParentFolderName(WScript.ScriptFullName)
command = """%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe"" -STA -NoProfile -ExecutionPolicy Bypass -File """ & folder & "\tools\serve.ps1"""
status = shell.Run(command, 0, True)
If status <> 0 Then MsgBox "RQ Translator could not start or stopped unexpectedly. Check your connection and run tools\serve.ps1 in PowerShell for details.", vbExclamation, "RQ Translator"
