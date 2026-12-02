// La portada de un juego (o su inicial si no tiene). Solo props.

import "./Portada.css";

interface Props {
  /** Data URL de la imagen, o `null` / `undefined` para mostrar la inicial. */
  url: string | null | undefined;
  nombre: string;
  tamano: "chica" | "grande";
  /** Texto alternativo; vacío si el nombre ya está al lado. */
  alt?: string;
}

function inicialDe(nombre: string): string {
  const primera = Array.from(nombre.trim())[0];
  return primera ? primera.toLocaleUpperCase() : "?";
}

export function Portada({ url, nombre, tamano, alt = "" }: Props) {
  return (
    <div className="portada" data-tamano={tamano}>
      {url ? (
        <img src={url} alt={alt} draggable={false} decoding="async" />
      ) : (
        <span className="portada-inicial" aria-hidden="true">
          {inicialDe(nombre)}
        </span>
      )}
    </div>
  );
}
