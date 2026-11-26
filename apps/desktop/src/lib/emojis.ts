// Emojis do seletor (C28): os mais usados, por categoria, com palavras de busca em português e inglês. Recentes ficam
// neste computador. Sem IO além do armazenamento local (testado em emojis.test.ts).

import { t } from "./i18n";

type Raw = [string, string];

const SMILEYS: Raw[] = [
  ["😀", "sorriso feliz grin smile happy"], ["😃", "sorriso feliz alegre smile"], ["😄", "rindo feliz laugh"],
  ["😁", "sorriso dentes grin"], ["😆", "risada laugh"], ["😅", "suor nervoso sweat"], ["🤣", "rolando de rir rofl"],
  ["😂", "chorando de rir lagrimas joy lol"], ["🙂", "sorriso leve slight smile"], ["😉", "piscada wink"],
  ["😊", "sorriso timido blush"], ["😇", "anjo inocente angel"], ["🥰", "apaixonado coracoes love"],
  ["😍", "olhos de coracao amor heart eyes"], ["🤩", "estrela incrivel star struck"], ["😘", "beijo kiss"],
  ["😋", "gostoso delicioso yum"], ["😛", "lingua tongue"], ["😜", "piscada lingua crazy"], ["🤪", "maluco zany"],
  ["🤗", "abraco hug"], ["🤭", "ops mao na boca oops"], ["🤫", "silencio shh"], ["🤔", "pensando hmm thinking"],
  ["🤐", "boca fechada zipper"], ["😐", "neutro neutral"], ["😑", "sem expressao expressionless"],
  ["😶", "sem boca no mouth"], ["😏", "sorriso de lado smirk"], ["🙄", "revirando os olhos eye roll"],
  ["😬", "careta grimace"], ["😌", "aliviado relieved"], ["😔", "pensativo triste pensive"], ["😪", "sono sleepy"],
  ["😴", "dormindo sleeping"], ["😷", "mascara doente mask sick"], ["🤒", "febre doente sick"], ["🤢", "enjoo nausea"],
  ["🤮", "vomito vomit"], ["🥵", "calor hot"], ["🥶", "frio cold"], ["😵", "tonto dizzy"], ["🤯", "cabeca explodindo mind blown"],
  ["🤠", "cowboy"], ["🥳", "festa party"], ["😎", "oculos legal cool"], ["🤓", "nerd"], ["😕", "confuso confused"],
  ["😟", "preocupado worried"], ["🙁", "triste leve frown"], ["😮", "surpreso wow"], ["😲", "espantado astonished"],
  ["😳", "corado envergonhado flushed"], ["🥺", "pidao por favor pleading"], ["😢", "chorando triste cry"],
  ["😭", "chorando muito sob"], ["😱", "grito medo scream"], ["😖", "confuso aflito confounded"], ["😞", "desapontado disappointed"],
  ["😓", "suando sweat"], ["😩", "cansado weary"], ["😫", "exausto tired"], ["🥱", "bocejo yawn"], ["😤", "bufando triumph"],
  ["😡", "bravo raiva angry"], ["😠", "zangado angry"], ["🤬", "palavrao cursing"], ["😈", "diabinho devil"],
  ["💀", "caveira morri skull dead"], ["💩", "coco poop"], ["🤡", "palhaco clown"], ["👻", "fantasma ghost"],
  ["👽", "alien"], ["🤖", "robo robot"], ["😺", "gato sorrindo cat"], ["🙈", "macaco nao vejo see no evil"],
];

const PEOPLE: Raw[] = [
  ["👍", "joinha ok legal positivo like thumbs up"], ["👎", "negativo dislike thumbs down"], ["👌", "ok perfeito"],
  ["✌️", "paz vitoria peace"], ["🤞", "dedos cruzados sorte fingers crossed"], ["🤟", "te amo love you"],
  ["🤘", "rock"], ["🤙", "me liga call me"], ["👈", "esquerda left"], ["👉", "direita right"], ["👆", "cima up"],
  ["👇", "baixo down"], ["☝️", "atencao index"], ["✋", "mao pare hand"], ["👋", "tchau oi wave"],
  ["👏", "palmas aplausos clap"], ["🙌", "celebrar raising hands"], ["👐", "maos abertas open hands"],
  ["🤝", "aperto de mao acordo handshake"], ["🙏", "por favor obrigado reza pray thanks"], ["💪", "forca musculo strong"],
  ["🫶", "maos coracao heart hands"], ["✍️", "escrevendo writing"], ["👀", "olhos olhando eyes"], ["🧠", "cerebro brain"],
  ["👶", "bebe baby"], ["🧒", "crianca child"], ["👦", "menino boy"], ["👧", "menina girl"], ["🧑", "pessoa person"],
  ["👨", "homem man"], ["👩", "mulher woman"], ["🧓", "idoso older"], ["👮", "policial police"], ["👷", "obra construction"],
  ["🧑‍💻", "programador computador technologist"], ["🧑‍🍳", "cozinheiro cook"], ["🧑‍🎓", "estudante formatura student"],
  ["🤷", "sei la shrug"], ["🤦", "facepalm"], ["🙋", "eu levantando a mao raising hand"], ["💃", "danca dancing"],
  ["🕺", "danca dancing"], ["🏃", "correndo running"], ["🚶", "andando walking"],
];

const SYMBOLS: Raw[] = [
  ["❤️", "coracao amor vermelho heart love red"], ["🧡", "coracao laranja orange heart"], ["💛", "coracao amarelo yellow heart"],
  ["💚", "coracao verde green heart"], ["💙", "coracao azul blue heart"], ["💜", "coracao roxo purple heart"],
  ["🖤", "coracao preto black heart"], ["🤍", "coracao branco white heart"], ["💔", "coracao partido broken heart"],
  ["💕", "coracoes hearts"], ["💖", "coracao brilhante sparkling heart"], ["💯", "cem perfeito hundred"],
  ["✅", "certo feito check"], ["❌", "errado x cross"], ["❗", "exclamacao importante"], ["❓", "pergunta duvida question"],
  ["⚠️", "aviso atencao warning"], ["🔥", "fogo top fire lit"], ["✨", "brilho sparkles"], ["⭐", "estrela star"],
  ["🌟", "estrela brilhante glowing star"], ["💥", "explosao boom"], ["💤", "sono zzz"], ["💬", "conversa balao chat"],
  ["🎉", "festa parabens tada party"], ["🎊", "confete confetti"], ["🎁", "presente gift"], ["🎂", "bolo aniversario birthday cake"],
  ["🏆", "trofeu campeao trophy"], ["🥇", "ouro primeiro gold medal"], ["⚽", "futebol bola soccer"], ["🏀", "basquete basketball"],
  ["🎮", "videogame jogo game"], ["🎵", "musica nota music"], ["🎶", "musica notas music"], ["📷", "camera foto"],
  ["📱", "celular phone"], ["💻", "computador notebook laptop"], ["📞", "telefone ligacao phone"], ["📌", "alfinete fixar pin"],
  ["📎", "clipe anexo clip"], ["🔒", "cadeado trancado lock"], ["🔑", "chave key"], ["💡", "ideia lampada idea"],
  ["📅", "calendario data calendar"], ["⏰", "despertador alarme alarm"], ["💰", "dinheiro money"], ["💸", "gastando money"],
  ["🛒", "compras carrinho cart"], ["📦", "pacote entrega package"], ["✈️", "aviao viagem airplane"], ["🚗", "carro car"],
  ["🏠", "casa home"], ["🏖️", "praia ferias beach"], ["⛪", "igreja church"], ["🏥", "hospital"],
];

const NATURE: Raw[] = [
  ["🐶", "cachorro dog"], ["🐱", "gato cat"], ["🐭", "rato mouse"], ["🐰", "coelho rabbit"], ["🦊", "raposa fox"],
  ["🐻", "urso bear"], ["🐼", "panda"], ["🐨", "coala koala"], ["🐯", "tigre tiger"], ["🦁", "leao lion"],
  ["🐮", "vaca cow"], ["🐷", "porco pig"], ["🐸", "sapo frog"], ["🐵", "macaco monkey"], ["🐔", "galinha chicken"],
  ["🐧", "pinguim penguin"], ["🐦", "passaro bird"], ["🦋", "borboleta butterfly"], ["🐢", "tartaruga turtle"],
  ["🐍", "cobra snake"], ["🐬", "golfinho dolphin"], ["🐟", "peixe fish"], ["🌸", "flor cerejeira flower"], ["🌹", "rosa rose"],
  ["🌻", "girassol sunflower"], ["🌷", "tulipa tulip"], ["🌱", "broto planta seedling"], ["🌳", "arvore tree"],
  ["🍀", "trevo sorte clover"], ["🌞", "sol sun"], ["🌙", "lua moon"], ["⛅", "nublado cloudy"], ["🌧️", "chuva rain"],
  ["⛈️", "tempestade storm"], ["❄️", "neve snow"], ["🌈", "arco iris rainbow"], ["🌊", "onda mar wave"],
];

const FOOD: Raw[] = [
  ["🍎", "maca apple"], ["🍌", "banana"], ["🍇", "uva grapes"], ["🍓", "morango strawberry"], ["🍉", "melancia watermelon"],
  ["🍊", "laranja orange"], ["🍍", "abacaxi pineapple"], ["🥑", "abacate avocado"], ["🍅", "tomate tomato"],
  ["🌽", "milho corn"], ["🥕", "cenoura carrot"], ["🍞", "pao bread"], ["🧀", "queijo cheese"], ["🍳", "ovo frito egg"],
  ["🍔", "hamburguer burger"], ["🍟", "batata frita fries"], ["🍕", "pizza"], ["🌭", "cachorro quente hot dog"],
  ["🌮", "taco"], ["🍝", "macarrao pasta"], ["🍣", "sushi"], ["🍜", "lamen sopa ramen"], ["🍦", "sorvete ice cream"],
  ["🍫", "chocolate"], ["🍪", "biscoito cookie"], ["🍰", "bolo cake"], ["🍿", "pipoca popcorn"], ["☕", "cafe coffee"],
  ["🍵", "cha tea"], ["🥤", "refrigerante soda"], ["🍺", "cerveja beer"], ["🍻", "brinde cervejas cheers"], ["🍷", "vinho wine"],
  ["🥂", "brinde taca champagne toast"], ["🍹", "drink coquetel cocktail"], ["🧉", "chimarrao mate"],
];

export const EMOJI_CATEGORIES = [
  { id: "smileys", label: t("Rostos"), icon: "😀", list: SMILEYS },
  { id: "people", label: t("Pessoas e gestos"), icon: "👍", list: PEOPLE },
  { id: "symbols", label: t("Coisas e símbolos"), icon: "❤️", list: SYMBOLS },
  { id: "nature", label: t("Natureza"), icon: "🌸", list: NATURE },
  { id: "food", label: t("Comida e bebida"), icon: "🍕", list: FOOD },
] as const;

const ALL: Raw[] = [...SMILEYS, ...PEOPLE, ...SYMBOLS, ...NATURE, ...FOOD];

/** Tira acentos e caixa, para buscar "coração" com "coracao". */
export function fold(s: string): string {
  return s.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

/** Emojis cujas palavras começam com cada termo buscado. */
export function searchEmojis(query: string, limit = 60): string[] {
  const terms = fold(query).split(/\s+/).filter(Boolean);
  if (terms.length === 0) return [];
  return ALL.filter(([, words]) => {
    const w = fold(words).split(" ");
    return terms.every((q) => w.some((x) => x.startsWith(q)));
  })
    .slice(0, limit)
    .map(([e]) => e);
}

const RECENT_KEY = "ponte.emojiRecentes";
const RECENT_MAX = 24;

export function recentEmojis(): string[] {
  try {
    const v = JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === "string").slice(0, RECENT_MAX) : [];
  } catch {
    return [];
  }
}

/** Põe o emoji no começo dos recentes (sem repetir). */
export function rememberEmoji(e: string): string[] {
  const next = [e, ...recentEmojis().filter((x) => x !== e)].slice(0, RECENT_MAX);
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(next));
  } catch {
    /* sem armazenamento: só não lembra */
  }
  return next;
}

/** Insere `e` no texto na posição do cursor; devolve o texto novo e o cursor depois do emoji. */
export function insertAt(text: string, caret: number, e: string): { text: string; caret: number } {
  const at = Math.max(0, Math.min(caret, text.length));
  return { text: text.slice(0, at) + e + text.slice(at), caret: at + e.length };
}
