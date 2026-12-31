<p align="center">
  <img src="docs/banner.png" alt="Oásis" width="100%">
</p>

<p align="center">
  <a href="#instalação">Instalação</a> ·
  <a href="#recursos">Recursos</a> ·
  <a href="#consumo">Consumo</a> ·
  <a href="#compilar">Compilar</a> ·
  <a href="#problemas-conhecidos">Problemas conhecidos</a>
</p>

## Sobre

O Oásis mostra FPS, temperatura, uso e consumo do computador sem ocupar a tela. Os números ficam em uma ilha presa na borda, que aparece quando você clica e some quando você sai. Durante o jogo, ela pode ser solta e virar uma overlay.

Para ver com calma, há uma janela com gráficos, histórico das partidas, gasto de energia e ferramentas de limpeza. O programa é escrito em Rust, não usa navegador embutido, não tem anúncios e não pede conta.

<p align="center">
  <img src="docs/abrir.png" alt="A ilha abrindo e passando pelas abas Resumo, Jogo, Mídia e Ações" width="100%">
</p>

O primeiro clique mostra os números. O segundo abre o painel, com quatro abas: Resumo, Jogo, Mídia e Ações.

## Recursos

### Solta da borda

Arraste a ilha para soltar. Ela pode flutuar em qualquer ponto da tela ou ficar presa no topo e nas laterais, onde os números passam para a vertical.

<p align="center">
  <img src="docs/soltar.png" alt="A ilha sendo solta, arrastada, presa na lateral e devolvida ao topo" width="100%">
</p>

### Avisos

A ilha avisa quando um jogo abre, quando a temperatura ou a memória passam do limite, quando o volume muda e quando a rede cai. Cada aviso pode ser desligado.

<p align="center">
  <img src="docs/avisos.png" alt="Avisos de jogo, temperatura, volume e memória" width="100%">
</p>

### Música

Quando a faixa muda, aparecem a capa, o nome e o tempo. A cor pode seguir a capa, o tema ou uma cor fixa. Anterior, pausar, próxima e volume ficam na aba Mídia.

<p align="center">
  <img src="docs/musica.png" alt="Aviso de troca de música" width="100%">
</p>

### Aparência

São quatro formatos (pílula, barra, lista e gráfico), vários materiais e brilho na borda. Também dá para mudar tamanho, opacidade, velocidade das animações e quais números aparecem.

<p align="center">
  <img src="docs/estilos.png" alt="Formatos, materiais e brilho da overlay" width="100%">
</p>

### Janela

<p align="center">
  <img src="docs/janela.png" alt="Navegação pelas páginas Painel, Desempenho, Otimização e Ilha" width="100%">
</p>

| Página | O que tem |
| --- | --- |
| Painel | Resumo do computador, histórico e consumo |
| Desempenho | Processador, placa de vídeo, memória, armazenamento e sistema em detalhe |
| Jogos | FPS, 1% low, frametime e histórico das partidas |
| Rede | Velocidade, latência e total usado |
| Otimização | Liberar memória e apagar arquivos temporários |
| Programas | O que está aberto e o que inicia com o sistema |
| Energia | Watts, custo na conta de luz, plano de energia e desligamento programado |
| Ilha e Ajustes | Conteúdo, aparência, comportamento e avisos |

| Energia | Tema claro |
| --- | --- |
| <img src="docs/tela-energia.png" alt="Página Energia"> | <img src="docs/tela-clara.png" alt="Painel no tema claro"> |

As animações foram gravadas no próprio programa, com números de exemplo.

## Consumo

| Situação | Memória | Processador |
| --- | --- | --- |
| Linux, só a ilha | 10 MB | 0,9% de um núcleo |
| Linux, janela aberta | 20 MB | 4% de um núcleo |
| Windows, uso normal por uma hora | 29 MB | 3,6% de um núcleo |

Medido no Ubuntu 22.04 (WSL) e no Windows 11. No Linux o valor é o PSS e no Windows é a memória privada, por isso os dois não se comparam direto. O resultado muda com o intervalo de atualização e as animações escolhidas.

## Instalação

Os arquivos ficam na página de [Releases](../../releases).

| Sistema | Arquivo |
| --- | --- |
| Windows 10 e 11 | `Oasis-Setup.exe` |
| Ubuntu, Debian e Mint | `oasis_1.0.0_amd64.deb` |
| Fedora, Arch, CachyOS, openSUSE e outras | `oasis-1.0.0-linux-x86_64.tar.gz` |

### Windows

Abra o `Oasis-Setup.exe`. O executável não é assinado, então o SmartScreen pode avisar: clique em **Mais informações** e depois em **Executar assim mesmo**.

O FPS no Windows precisa de permissão de administrador.

### Debian, Ubuntu e Mint

```sh
sudo apt install ./oasis_1.0.0_amd64.deb
```

### Outras distribuições

```sh
tar xzf oasis-1.0.0-linux-x86_64.tar.gz
cd oasis-1.0.0-linux-x86_64
./instalar.sh
```

Não precisa de senha. Para remover: `~/.local/bin/oasis --uninstall`.

É preciso ter glibc 2.34 ou mais nova (Ubuntu 22.04, Debian 12, Fedora 35 em diante).

## Atalhos

| Atalho | Ação |
| --- | --- |
| `Ctrl+Shift+G` | Mostra ou esconde a ilha |
| `Ctrl+Shift+L` | Liga ou desliga o clique atravessando a ilha |

No Wayland os atalhos só funcionam com a janela do Oásis em uso.

## Compilar

É preciso ter o [Rust](https://rustup.rs) instalado.

No Linux, instale antes as bibliotecas (nomes do Ubuntu):

```sh
sudo apt install build-essential libx11-dev libxext-dev libxrandr-dev libcairo2-dev libpango1.0-dev libfontconfig-dev libglib2.0-dev
```

Depois:

```sh
cargo build --release
```

Para gerar o `.deb` e o `.tar.gz`:

```sh
bash empacotar/pacotes-linux.sh . target/release/oasis dist
```

## Problemas conhecidos

**FPS não aparece no Linux.** O Oásis não injeta nada nos jogos, então só consegue contar quadros de jogos que rodam pelo X11 ou XWayland. Em jogos rodando direto no Wayland, coloque nas opções de inicialização da Steam:

```
PROTON_ENABLE_WAYLAND=0 SDL_VIDEODRIVER=x11 %command%
```

Se ainda assim não aparecer, rode com o jogo aberto e em primeiro plano, e anexe o arquivo em uma [issue](../../issues):

```sh
~/.local/bin/oasis --fps-test 30 ~/oasis-fps.txt
```

(no `.deb`, use `oasis` no lugar de `~/.local/bin/oasis`)

**GNOME sem ícone na bandeja.** Instale a extensão AppIndicator (o Ubuntu já vem com ela).

**Watts do processador com `~`.** O sistema não deixou ler o sensor, então o valor é uma estimativa.

**Onde foi testado.** Windows 11 e Ubuntu 22.04. Relatos de outras distribuições e placas são bem-vindos.

## Licença

O código está sob a [licença MIT](LICENSE). Os ícones e a fonte mantêm as licenças deles, listadas abaixo.

## Créditos

- Ícones: [Solar Icon Set](https://www.figma.com/community/file/1166831539721848736), de 480 Design e R4IN80W, sob [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)
- Fonte: [Inter](https://github.com/rsms/inter), sob a SIL Open Font License

Produzido por **Dedecofy**.
