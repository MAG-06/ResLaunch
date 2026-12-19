@echo off
setlocal enableextensions

rem Uso: preparar.cmd debug | release
rem Arma dist-msix\ con el .exe, el manifiesto y los iconos del manifiesto
rem (los base y todas sus variantes por escala y targetsize).
rem NO empaqueta, NO firma, NO registra y NO pide administrador.
rem El paquete final lo arma winapp CLI (deja su copia en dist-msix-appx\,
rem que este script no toca).

set "MODO=%~1"
if /i "%MODO%"=="debug" (
  set "PERFIL=debug"
  set "ARGS=--debug --no-bundle"
) else if /i "%MODO%"=="release" (
  set "PERFIL=release"
  set "ARGS=--no-bundle"
) else (
  echo Uso: %~nx0 debug ^| release
  exit /b 2
)

rem Raiz del proyecto = carpeta padre de este script (msix\). Admite espacios.
pushd "%~dp0.." || (echo ERROR: no se pudo entrar a la carpeta del proyecto.& exit /b 1)
set "RAIZ=%CD%"

set "EXE=%RAIZ%\src-tauri\target\%PERFIL%\reslaunch.exe"
set "MANIFIESTO=%RAIZ%\msix\Package.appxmanifest"
set "ICONOS=%RAIZ%\src-tauri\icons"
set "SALIDA=%RAIZ%\dist-msix"

if not exist "%MANIFIESTO%" (echo ERROR: falta el manifiesto: "%MANIFIESTO%".& popd & exit /b 1)
if not exist "%ICONOS%\" (echo ERROR: falta la carpeta de iconos: "%ICONOS%".& popd & exit /b 1)

echo [1/3] Compilando (%PERFIL%)...
call npm run tauri build -- %ARGS%
if errorlevel 1 (echo ERROR: la compilacion fallo.& popd & exit /b 1)
if not exist "%EXE%" (echo ERROR: no aparecio el ejecutable: "%EXE%".& popd & exit /b 1)

echo [2/3] Preparando dist-msix...
if exist "%SALIDA%\" rmdir /s /q "%SALIDA%"
if exist "%SALIDA%\" (echo ERROR: no se pudo borrar "%SALIDA%" por completo. Cierre ResLaunch e intentelo otra vez.& popd & exit /b 1)
mkdir "%SALIDA%\Assets" || (echo ERROR: no se pudo crear "%SALIDA%\Assets".& popd & exit /b 1)

echo [3/3] Copiando archivos...
copy /y "%EXE%" "%SALIDA%\reslaunch.exe" >nul || (echo ERROR: no se pudo copiar el ejecutable.& popd & exit /b 1)
copy /y "%MANIFIESTO%" "%SALIDA%\Package.appxmanifest" >nul || (echo ERROR: no se pudo copiar el manifiesto.& popd & exit /b 1)
rem Iconos: el base y todas sus variantes por escala.
for %%A in (StoreLogo Square44x44Logo Square150x150Logo) do (
  copy /y "%ICONOS%\%%A.png" "%SALIDA%\Assets\%%A.png" >nul || (echo ERROR: falta el icono %%A.png.& popd & exit /b 1)
  copy /y "%ICONOS%\%%A.scale-*.png" "%SALIDA%\Assets\" >nul || (echo ERROR: faltan las escalas de %%A.& popd & exit /b 1)
)
rem Variantes targetsize (con placa y _altform-unplated) solo del icono de 44x44.
copy /y "%ICONOS%\Square44x44Logo.targetsize-*.png" "%SALIDA%\Assets\" >nul || (echo ERROR: faltan las variantes targetsize de Square44x44Logo.& popd & exit /b 1)

popd
echo.
echo OK: dist-msix listo.
exit /b 0
