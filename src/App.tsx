import "./App.css";

import { SesionProvider } from "./contexto/SesionContext";
import { PruebaPantalla } from "./vistas/PruebaPantalla";

function App() {
  return (
    <SesionProvider>
      <PruebaPantalla />
    </SesionProvider>
  );
}

export default App;
