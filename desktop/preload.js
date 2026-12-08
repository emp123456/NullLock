// Ponte mínima entre a janela e o processo principal.
// Só expõe os controles de janela — nenhuma API de cofre (toda a criptografia
// fica no processo Rust, que roda localmente).
const { contextBridge, ipcRenderer, webUtils } = require('electron')

contextBridge.exposeInMainWorld('nullockWindow', {
  minimize: () => ipcRenderer.send('win:min'),
  toggleMax: () => ipcRenderer.send('win:max'),
  close: () => ipcRenderer.send('win:close'),
  // Caminho real de arquivos arrastados do gerenciador para a fila de
  // trancamento (File.path foi removido no Electron 32).
  getPathForFile: (file) => webUtils.getPathForFile(file),
})
