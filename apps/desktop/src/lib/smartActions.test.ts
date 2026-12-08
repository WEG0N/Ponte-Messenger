import { describe, expect, it } from "vitest";
import { findCopyables, validCnpj, validCpf } from "./smartCopy";
import { findDate, icsStamp } from "./dateDetect";
import { formatCoords, parseCoords } from "./location";

describe("copiar com um clique", () => {
  it("confere CPF e CNPJ pelos dígitos verificadores", () => {
    expect(validCpf("529.982.247-25")).toBe(true);
    expect(validCpf("529.982.247-24")).toBe(false);
    expect(validCpf("111.111.111-11")).toBe(false);
    expect(validCnpj("11.222.333/0001-81")).toBe(true);
    expect(validCnpj("11.222.333/0001-80")).toBe(false);
  });

  it("acha chave Pix de vários tipos", () => {
    expect(findCopyables("meu pix é 529.982.247-25")).toEqual([{ kind: "pix_key", value: "52998224725" }]);
    expect(findCopyables("Pix: Fulano@Exemplo.com")).toEqual([{ kind: "pix_key", value: "fulano@exemplo.com" }]);
    expect(findCopyables("chave pix (11) 98765-4321")).toEqual([{ kind: "pix_key", value: "+5511987654321" }]);
    expect(findCopyables("pix 123e4567-e89b-12d3-a456-426614174000")[0]?.kind).toBe("pix_key");
  });

  it("acha Pix copia e cola, boleto, CNPJ e CEP", () => {
    const code = "00020126580014br.gov.bcb.pix0136123e4567-e89b-12d3-a456-4266141740005204000053039865802BR5913FULANO6008BRASILIA62070503***63041D3D";
    expect(findCopyables(`segue o código ${code}`)).toEqual([{ kind: "pix_code", value: code }]);
    expect(findCopyables("boleto: 23793.38128 60082.677159 66000.063304 1 84340000025000")).toEqual([
      { kind: "boleto", value: "23793381286008267715966000063304184340000025000" },
    ]);
    expect(findCopyables("CNPJ 11.222.333/0001-81, CEP 01310-100")).toEqual([
      { kind: "cnpj", value: "11222333000181" },
      { kind: "cep", value: "01310-100" },
    ]);
  });

  it("não inventa nada em texto comum", () => {
    expect(findCopyables("oi, tudo bem? te ligo às 15h")).toEqual([]);
    expect(findCopyables("meu número é 11987654321")).toEqual([]);
    expect(findCopyables("CPF 111.111.111-11")).toEqual([]);
  });
});

describe("data vira compromisso", () => {
  // Segunda, 7/12/2026, 10:00.
  const now = new Date(2026, 11, 7, 10, 0);

  it("entende os jeitos comuns de marcar", () => {
    expect(findDate("reunião amanhã às 15h", now)?.start).toEqual(new Date(2026, 11, 8, 15, 0));
    expect(findDate("pode ser 12/12 às 9h30?", now)?.start).toEqual(new Date(2026, 11, 12, 9, 30));
    expect(findDate("sexta às 10:00 no escritório", now)?.start).toEqual(new Date(2026, 11, 11, 10, 0));
    expect(findDate("dia 20 às 8h", now)?.start).toEqual(new Date(2026, 11, 20, 8, 0));
    expect(findDate("depois de amanhã 14h", now)?.start).toEqual(new Date(2026, 11, 9, 14, 0));
    expect(findDate("05/01/2027 as 18 horas", now)?.start).toEqual(new Date(2027, 0, 5, 18, 0));
  });

  it("dia da semana que já passou hoje vai para a semana seguinte", () => {
    expect(findDate("segunda às 9h", now)?.start).toEqual(new Date(2026, 11, 14, 9, 0));
    expect(findDate("segunda às 11h", now)?.start).toEqual(new Date(2026, 11, 7, 11, 0));
  });

  it("ignora datas sem horário e horários impossíveis", () => {
    expect(findDate("nasceu em 12/03", now)).toBeNull();
    expect(findDate("amanhã às 25h", now)).toBeNull();
    expect(findDate("31/02 às 10h", now)).toBeNull();
  });

  it("formata para o calendário em hora local", () => {
    expect(icsStamp(new Date(2026, 11, 12, 9, 5))).toBe("20261212T090500");
  });
});

describe("localização colada", () => {
  it("lê coordenadas e links de mapa", () => {
    expect(parseCoords("-23.5505, -46.6333")).toEqual({ lat: -23.5505, lng: -46.6333 });
    expect(parseCoords("-23,5505 -46,6333")).toEqual({ lat: -23.5505, lng: -46.6333 });
    expect(parseCoords("geo:-23.5505,-46.6333")).toEqual({ lat: -23.5505, lng: -46.6333 });
    expect(parseCoords("https://www.google.com/maps/place/Sé/@-23.5505,-46.6333,17z")).toEqual({ lat: -23.5505, lng: -46.6333 });
    expect(parseCoords("https://maps.google.com/?q=-23.5505,-46.6333")).toEqual({ lat: -23.5505, lng: -46.6333 });
    expect(parseCoords("https://www.openstreetmap.org/?mlat=-23.5505&mlon=-46.6333#map=16")).toEqual({ lat: -23.5505, lng: -46.6333 });
  });

  it("recusa o que não é coordenada", () => {
    expect(parseCoords("rua tal, 123")).toBeNull();
    expect(parseCoords("95, 10")).toBeNull();
    expect(parseCoords("")).toBeNull();
    expect(formatCoords({ lat: -23.5505, lng: -46.6333 })).toBe("-23.550500, -46.633300");
  });
});
